//! Plan, stage, verify and commit a package (docs/02 state machine, docs/09).
//!
//! Every output is written into a private staging directory inside the
//! destination (same filesystem), verified there, and only then moved into
//! place. A failure or cancellation before commit leaves the destination as
//! it was; a failure during commit rolls back the files already moved.
//! Nothing outside the listed output paths is ever touched or deleted, so
//! saves and unrelated files are safe.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use johjoh_ctr::inspect::{check, inspect, Expected};
use johjoh_ctr::tools::Tools;
use johjoh_profiles::bundle::{sha256_file, Bundle};
use johjoh_profiles::{Game, Port};
use johjoh_rom::{nitrofs, VerifiedRom};

use crate::art::{self, ForwarderArt};
use crate::kohjoh_config;
use crate::{App, BuildRequest, Cancel, Error, ErrorKind, Event, Events, Stage};

pub const BUILD_JSON: &str = "johjoh-build.json";

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OutputKind {
    Pak,
    Manifest,
    App,
    Cia,
    /// One managed, user-owned Kohjoh config file; never a replaceable
    /// Johjoh-generated artifact.
    KohjohConfig,
    BuildRecord,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct PlannedOutput {
    /// Path relative to the destination, '/'-separated.
    pub path: String,
    pub game: Option<Game>,
    pub kind: OutputKind,
    pub exists: bool,
    pub estimated_size: Option<u64>,
    /// For the managed Kohjoh config only: SHA-256 of the bytes observed at
    /// plan time, re-checked immediately before replacement.
    pub preimage_hash: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub roms: Vec<VerifiedRom>,
    pub outputs: Vec<PlannedOutput>,
    pub destination: PathBuf,
}

impl Plan {
    pub fn conflicts(&self) -> Vec<&PlannedOutput> {
        self.outputs
            .iter()
            .filter(|o| o.exists && o.kind != OutputKind::BuildRecord && o.kind != OutputKind::KohjohConfig)
            .collect()
    }
    pub fn estimated_bytes(&self) -> u64 {
        self.outputs.iter().filter_map(|o| o.estimated_size).sum()
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct WrittenOutput {
    pub path: String,
    pub game: Option<Game>,
    pub kind: OutputKind,
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct BuildReport {
    pub destination: PathBuf,
    pub outputs: Vec<WrittenOutput>,
    pub warnings: Vec<String>,
}

impl BuildReport {
    /// Number of games installed, not the number of files written: the
    /// managed config is an extra output and must not inflate the status line.
    pub fn game_count(&self) -> usize {
        let mut games = std::collections::BTreeSet::new();
        for o in &self.outputs {
            if let Some(g) = o.game {
                games.insert(g);
            }
        }
        games.len()
    }
}

pub(crate) fn ev(events: &mut dyn Events, game: Option<Game>, stage: Stage, done: u64, total: Option<u64>, note: impl Into<String>) {
    events.emit(Event { game, stage, done, total, note: note.into() });
}

fn invalid(m: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidArguments, m)
}

/// The SD-root tree Johjoh always installs. No other layout exists.
fn rel_paths(game: Game) -> (String, String, String, String) {
    let p = game.profile();
    (
        format!("{}/{}.pak", p.sd_data_dir, p.pak_stem),
        format!("{}/{}.manifest.json", p.sd_data_dir, p.pak_stem),
        format!("3ds/{}", p.app_3dsx_name),
        format!("cias/{}", p.cia_name),
    )
}

/// Pure output plan: every game always gets PAK, manifest, freshly downloaded
/// `.3dsx`, forwarder CIA, plus one shared build record. At most one Kohjoh
/// config is managed for all HG/SS games together; Platinum (Sinjoh) never
/// gets one. Kept independent of ROM verification so the completeness
/// invariant is directly testable.
fn plan_outputs(games: &[Game]) -> Vec<PlannedOutput> {
    let mut outputs = Vec::new();
    for &game in games {
        let (pak, manifest, app, cia) = rel_paths(game);
        outputs.push(PlannedOutput { path: pak, game: Some(game), kind: OutputKind::Pak, exists: false, estimated_size: None, preimage_hash: None });
        outputs.push(PlannedOutput { path: manifest, game: Some(game), kind: OutputKind::Manifest, exists: false, estimated_size: None, preimage_hash: None });
        outputs.push(PlannedOutput { path: app, game: Some(game), kind: OutputKind::App, exists: false, estimated_size: None, preimage_hash: None });
        outputs.push(PlannedOutput { path: cia, game: Some(game), kind: OutputKind::Cia, exists: false, estimated_size: None, preimage_hash: None });
    }
    if games.iter().any(|g| g.profile().port == Port::Kohjoh) {
        outputs.push(PlannedOutput { path: kohjoh_config::CONFIG_REL_PATH.into(), game: None, kind: OutputKind::KohjohConfig, exists: false, estimated_size: Some(128), preimage_hash: None });
    }
    outputs.push(PlannedOutput { path: BUILD_JSON.into(), game: None, kind: OutputKind::BuildRecord, exists: false, estimated_size: None, preimage_hash: None });
    outputs
}

fn to_native(dest: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(dest.to_path_buf(), |p, c| p.join(c))
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).map(|m| m.file_type().is_symlink()).unwrap_or(false)
}

/// Defensive backstop: johjoh's owned outputs are fixed `.pak`,
/// `.manifest.json`, `.3dsx`, `.cia` and build-record paths. If a path ever
/// looks like save data, refuse it rather than risk deleting a player's
/// progress. Nothing in the normal flow matches this.
fn refuse_save_path(rel: &str) -> Result<(), Error> {
    let lower = rel.to_ascii_lowercase();
    let save_dir = rel.split('/').any(|c| c.eq_ignore_ascii_case("save") || c.eq_ignore_ascii_case("saves"));
    if lower.ends_with(".sav") || lower.ends_with(".dsv") || save_dir {
        return Err(Error::new(
            ErrorKind::DestinationConflict,
            format!("refusing to touch possible save data: {rel}"),
        ));
    }
    Ok(())
}

/// Refuse destinations that are files, symlinks, or the system drive root.
fn check_destination(dest: &Path) -> Result<(), Error> {
    if dest.as_os_str().is_empty() {
        return Err(invalid("no destination folder was given"));
    }
    if dest.exists() && !dest.is_dir() {
        return Err(invalid(format!("the destination {} is a file, not a folder", dest.display())));
    }
    if is_link(dest) {
        return Err(invalid("the destination is a symbolic link; choose the real folder"));
    }
    #[cfg(windows)]
    if let (Some(sys), Ok(canon)) = (std::env::var_os("SystemDrive"), dest.canonicalize()) {
        let sys_root = PathBuf::from(format!("{}\\", sys.to_string_lossy())).canonicalize().ok();
        if sys_root.as_deref() == Some(canon.as_path()) {
            return Err(invalid("the destination is the root of the system drive; choose your SD card or a folder"));
        }
    }
    #[cfg(unix)]
    if dest.canonicalize().ok().as_deref() == Some(Path::new("/")) {
        return Err(invalid("the destination is the filesystem root; choose your SD card or a folder"));
    }
    if !dest.exists() {
        match dest.parent() {
            Some(p) if p.as_os_str().is_empty() || p.is_dir() => {}
            _ => return Err(invalid(format!("the destination's parent folder does not exist: {}", dest.display()))),
        }
    }
    Ok(())
}

/// Verify inputs and compute every output path, without writing anything.
pub fn plan(req: &BuildRequest, events: &mut dyn Events, cancel: &Cancel) -> Result<Plan, Error> {
    if req.roms.is_empty() {
        return Err(invalid("no ROM was given; Johjoh installs verified game ROMs"));
    }
    if req.roms.len() > 3 {
        return Err(invalid("Johjoh accepts at most three ROMs"));
    }
    check_destination(&req.destination)?;

    let mut roms = Vec::new();
    for (i, path) in req.roms.iter().enumerate() {
        let n = req.roms.len() as u64;
        ev(events, None, Stage::VerifyRom, i as u64, Some(n), format!("checking ROM {} of {n}", i + 1));
        let flag = cancel.clone();
        let rom = johjoh_rom::inspect(path, &mut |_d: u64, _t: u64| !flag.is_cancelled())?;
        ev(events, Some(rom.game), Stage::VerifyRom, i as u64 + 1, Some(n), format!("{} · SHA-1 {}", rom.identity.label, rom.sha1_short()));
        roms.push(rom);
    }
    let mut games: Vec<Game> = roms.iter().map(|r| r.game).collect();
    games.sort();
    if games.windows(2).any(|w| w[0] == w[1]) {
        return Err(invalid("the same game was given twice"));
    }

    let dest = &req.destination;
    // Outputs must never alias a source ROM.
    let rom_paths: Vec<PathBuf> = roms.iter().filter_map(|r| r.path.canonicalize().ok()).collect();
    let mut outputs = plan_outputs(&games);
    for o in &mut outputs {
        let native = to_native(dest, &o.path);
        o.exists = native.exists() || is_link(&native);
        o.estimated_size = match o.kind {
            OutputKind::Pak => roms.iter().find(|r| Some(r.game) == o.game).map(|r| r.length),
            OutputKind::Manifest => Some(64 << 10),
            OutputKind::App => Some(6 << 20),
            OutputKind::Cia => Some(512 << 10),
            OutputKind::KohjohConfig => Some(128),
            OutputKind::BuildRecord => Some(4 << 10),
        };
    }
    for o in &outputs {
        let native = to_native(dest, &o.path);
        if let Ok(c) = native.canonicalize() {
            if rom_paths.contains(&c) {
                return Err(Error::new(ErrorKind::DestinationConflict, format!("{} would overwrite your ROM", o.path)));
            }
        }
        // No owned output path may pass through a symlink/junction.
        let mut p = native.clone();
        while let Some(parent) = p.parent() {
            if parent == dest || !parent.starts_with(dest) {
                break;
            }
            if is_link(parent) {
                return Err(Error::new(ErrorKind::DestinationConflict, format!("{} is redirected by a link; refusing", parent.display())));
            }
            p = parent.to_path_buf();
        }
        if is_link(&native) {
            return Err(Error::new(ErrorKind::DestinationConflict, format!("{} is a link; refusing", o.path)));
        }
    }
    // A user-edited config is never overwritten blindly. Record exactly what
    // is on the card now; `commit` re-checks this hash just before replacing.
    for o in &mut outputs {
        if o.kind != OutputKind::KohjohConfig {
            continue;
        }
        let native = to_native(dest, &o.path);
        if !native.exists() {
            continue;
        }
        let text = fs::read_to_string(&native).map_err(|e| {
            Error::new(ErrorKind::InvalidArguments, format!("{} cannot be read as text: {e}", o.path))
        })?;
        if text.len() > kohjoh_config::MAX_CONFIG_BYTES {
            return Err(Error::new(
                ErrorKind::InvalidArguments,
                format!("{} is larger than the {} bytes Kohjoh can read; Johjoh will not truncate it", o.path, kohjoh_config::MAX_CONFIG_BYTES),
            ));
        }
        o.preimage_hash = Some(sha256_file(&native)?);
    }
    let plan = Plan { roms, outputs, destination: dest.clone() };
    if !req.overwrite_generated {
        let c = plan.conflicts();
        if !c.is_empty() {
            let list: Vec<&str> = c.iter().map(|o| o.path.as_str()).collect();
            return Err(Error::new(
                ErrorKind::DestinationConflict,
                format!(
                    "these files already exist at the destination: {}. Johjoh will replace only files it made, never saves or unrelated files; choose Replace to continue",
                    list.join(", ")
                ),
            ));
        }
    }
    Ok(plan)
}

/// Removes the staging directory however the build ends.
struct StagingGuard(PathBuf);

impl Drop for StagingGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run_id() -> String {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{}-{:x}", std::process::id(), t)
}

pub(crate) fn check_cancel(cancel: &Cancel) -> Result<(), Error> {
    if cancel.is_cancelled() {
        Err(Error::new(ErrorKind::Cancelled, "cancelled; nothing was changed at the destination"))
    } else {
        Ok(())
    }
}

/// Execute a plan. Verifies everything before committing.
pub fn execute(
    req: &BuildRequest,
    plan: &Plan,
    bundle: &Bundle,
    apps: &BTreeMap<Game, App>,
    events: &mut dyn Events,
    cancel: &Cancel,
) -> Result<BuildReport, Error> {
    let dest = &plan.destination;
    fs::create_dir_all(dest)?;
    let run = run_id();
    let staging = dest.join(format!(".johjoh-staging-{run}"));
    fs::create_dir(&staging)?;
    let _guard = StagingGuard(staging.clone());
    let mut warnings = Vec::new();

    // 1. ROM-derived HOME Menu art first: it is the most likely failure, and cheap.
    let mut arts: BTreeMap<Game, ForwarderArt> = BTreeMap::new();
    for rom in &plan.roms {
        check_cancel(cancel)?;
        ev(events, Some(rom.game), Stage::ReadBanner, 0, None, "reading the icon and titles");
        ev(events, Some(rom.game), Stage::ComposeTitle, 0, None, "composing the title screen and its 3D banner");
        let a = art::original(rom, req.title_image.as_deref())?;
        if a.origin == "user_override" {
            warnings.push(format!("{}: the banner is a developer-supplied image, not the composed title screen", rom.game));
        }
        arts.insert(rom.game, a);
    }
    let tools = Tools::from_bundle(bundle)?;

    let mut staged: Vec<(PlannedOutput, PathBuf)> = Vec::new();
    let stage_path = |rel: &str| -> Result<PathBuf, Error> {
        let p = to_native(&staging, rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent)?;
        }
        Ok(p)
    };

    for o in &plan.outputs {
        check_cancel(cancel)?;
        let game = o.game;
        let target = stage_path(&o.path)?;
        match o.kind {
            OutputKind::Pak => {
                let rom = plan.roms.iter().find(|r| Some(r.game) == game).unwrap();
                write_pak(rom, &target, events, cancel)?;
            }
            OutputKind::Manifest => {
                let rom = plan.roms.iter().find(|r| Some(r.game) == game).unwrap();
                let mut f = rom.open()?;
                let fs_ = nitrofs::parse(&mut f, &rom.header, rom.length, rom.profile.nitrofs)?;
                fs::write(&target, johjoh_pak::manifest_json(&rom.sha1_hex(), &fs_.entries))?;
            }
            OutputKind::App => {
                let g = game.unwrap();
                let app = apps.get(&g).ok_or_else(|| {
                    Error::new(ErrorKind::Release, format!("no .3dsx was resolved for {g}"))
                })?;
                ev(events, game, Stage::StageApp, 0, None, format!("staging {}", g.profile().app_3dsx_name));
                fs::copy(&app.path, &target)?;
                if !sha256_file(&target)?.eq_ignore_ascii_case(&app.sha256) {
                    return Err(Error::new(ErrorKind::Verification, format!("the staged {} does not match {}", o.path, app.path.display())));
                }
            }
            OutputKind::Cia => {
                let g = game.unwrap();
                let a = &arts[&g];
                build_cia(bundle, &tools, g, a, &staging, &target, events, cancel)?;
            }
            OutputKind::KohjohConfig => {
                // Managed merge, in staging only: the live file is read but
                // never written here. Commit re-checks its preimage hash.
                let live = to_native(dest, &o.path);
                let existing = if live.exists() { fs::read_to_string(&live)? } else { String::new() };
                let merged = kohjoh_config::merge_field_scale(&existing, req.field_scale)?;
                fs::write(&target, merged)?;
            }
            OutputKind::BuildRecord => continue, // written after everything else
        }
        staged.push((o.clone(), target));
    }

    // The ROMs must not have changed underneath us.
    for rom in &plan.roms {
        rom.check_unchanged()?;
    }

    let mut outputs = Vec::new();
    for (o, p) in &staged {
        outputs.push(WrittenOutput { path: o.path.clone(), game: o.game, kind: o.kind, sha256: sha256_file(p)?, size: fs::metadata(p)?.len() });
    }
    if let Some(o) = plan.outputs.iter().find(|o| o.kind == OutputKind::BuildRecord) {
        let target = stage_path(&o.path)?;
        let text = build_record(plan, bundle, apps, &arts, &outputs, &to_native(dest, BUILD_JSON))?;
        fs::write(&target, text)?;
        outputs.push(WrittenOutput { path: o.path.clone(), game: None, kind: o.kind, sha256: sha256_file(&target)?, size: fs::metadata(&target)?.len() });
        staged.push((o.clone(), target));
    }

    check_cancel(cancel)?;
    ev(events, None, Stage::Commit, 0, Some(staged.len() as u64), "moving files into place");
    let hashes: BTreeMap<String, String> = outputs.iter().map(|o| (o.path.clone(), o.sha256.clone())).collect();
    commit(dest, &run, &staged, &hashes, req.overwrite_generated)?;
    ev(events, None, Stage::Done, staged.len() as u64, Some(staged.len() as u64), "done");
    Ok(BuildReport { destination: dest.clone(), outputs, warnings })
}

fn write_pak(rom: &VerifiedRom, target: &Path, events: &mut dyn Events, cancel: &Cancel) -> Result<(), Error> {
    let g = Some(rom.game);
    ev(events, g, Stage::ParseNitroFs, 0, None, "reading the game's file table");
    let mut src = rom.open()?;
    let fs_ = nitrofs::parse(&mut src, &rom.header, rom.length, rom.profile.nitrofs)?;
    let s = fs_.summary();
    let layout = johjoh_pak::plan(&fs_.entries)?;
    ev(events, g, Stage::WritePak, 0, Some(layout.total_size), format!("{} files, {} MiB", s.files, s.bytes >> 20));
    let digests = {
        let mut out = BufWriter::with_capacity(1 << 20, File::create(target)?);
        let mut last = 0u64;
        let mut progress = |done: u64, total: u64| {
            // ~1% steps keep the event stream small.
            if done - last >= total / 100 || done == total {
                last = done;
                events.emit(Event { game: g, stage: Stage::WritePak, done, total: Some(total), note: String::new() });
            }
            !cancel.is_cancelled()
        };
        let d = johjoh_pak::write(&mut src, &layout, rom.profile.pak_build_id, &rom.sha1, &mut out, &mut progress)?;
        let f = out.into_inner().map_err(|e| e.into_error())?;
        f.sync_all()?;
        d
    };
    ev(events, g, Stage::VerifyPak, 0, None, "reading the pack back");
    let mut f = File::open(target)?;
    let len = f.metadata()?.len();
    let (header, back) = johjoh_pak::read_verify(&mut f, len)?;
    let ok = header.build_id == rom.profile.pak_build_id
        && header.rom_sha1 == rom.sha1
        && header.records.len() == layout.records.len()
        && header.records.iter().zip(&layout.records).all(|(h, r)| h.0 == r.id && h.1 == r.offset && h.2 == r.size)
        && back == digests
        && len == layout.total_size;
    if !ok {
        return Err(Error::new(ErrorKind::Verification, format!("{}.pak did not read back correctly; nothing was changed", rom.profile.pak_stem)));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn build_cia(
    bundle: &Bundle,
    tools: &Tools,
    game: Game,
    art: &ForwarderArt,
    staging: &Path,
    target: &Path,
    events: &mut dyn Events,
    cancel: &Cancel,
) -> Result<(), Error> {
    let p = game.profile();
    let g = bundle.game(game)?;
    let elf = bundle.verified_ref(&g.forwarder_elf)?;
    let rsf = bundle.verified_ref(&g.forwarder_rsf)?;
    let wav = bundle.verified_ref(&bundle.manifest.banner.silence_wav)?;
    let work = staging.join(format!("work-{}", p.key));
    fs::create_dir_all(&work)?;
    ev(events, Some(game), Stage::AssembleCia, 0, None, format!("makerom {} · bannertool {}", tools.makerom.version, tools.bannertool.version));
    let inputs = johjoh_ctr::cia::ForwarderInputs {
        elf: &elf,
        rsf: &rsf,
        silence_wav: &wav,
        banner: &art.banner,
        banner_cgfx: art.banner_cgfx.as_deref(),
        smdh: &art.smdh,
        version: g.cia_version,
    };
    let built = johjoh_ctr::cia::build(tools, &inputs, &work, cancel.flag())?;
    ev(events, Some(game), Stage::InspectCia, 0, None, "inspecting the CIA");
    let report = inspect(&built.path)?;
    check(&report, &Expected { title_id: p.title_id(), product_code: p.product_code, version: g.cia_version, smdh: &art.smdh })?;
    fs::rename(&built.path, target)?;
    let _ = fs::remove_dir_all(&work);
    Ok(())
}

fn build_record(
    plan: &Plan,
    bundle: &Bundle,
    apps: &BTreeMap<Game, App>,
    arts: &BTreeMap<Game, ForwarderArt>,
    outputs: &[WrittenOutput],
    existing: &Path,
) -> Result<String, Error> {
    use serde_json::{json, Map, Value};
    // Merge with a previous johjoh record so a later install into the same
    // SD card keeps every game's entry. Partial builds no longer exist, but
    // earlier Johjoh output must survive.
    let mut games: Map<String, Value> = fs::read_to_string(existing)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v.get("johjoh_build").is_some())
        .and_then(|v| v.get("games").and_then(|g| g.as_object().cloned()))
        .unwrap_or_default();
    for rom in &plan.roms {
        let g = rom.game;
        let gb = bundle.game(g)?;
        let app = apps.get(&g).expect("every planned app has fresh release provenance");
        // Keep earlier outputs this run did not rewrite.
        let mut outs: Map<String, Value> = games
            .get(g.key())
            .and_then(|v| v.get("outputs"))
            .and_then(|o| o.as_object().cloned())
            .unwrap_or_default();
        for o in outputs.iter().filter(|o| o.game == Some(g)) {
            let mut entry = json!({
                "sha256": o.sha256,
                "size": o.size,
                "rom_sha1": rom.sha1_hex(),
                "port_version": app.version,
            });
            if o.kind == OutputKind::Cia {
                entry["art"] = json!(arts.get(&g).map(|a| a.origin));
            }
            outs.insert(o.path.clone(), entry);
        }
        games.insert(
            g.key().into(),
            json!({
                "rom_sha1": rom.sha1_hex(),
                "rom": rom.identity.label,
                "art": arts.get(&g).map(|a| a.origin),
                "port_version": app.version,
                "app_3dsx_sha256": app.sha256,
                "app_source": json!({
                    "kind": app.origin.record(),
                    "repo": app.origin.repo,
                    "tag": app.origin.tag,
                    "url": app.origin.url,
                    "digest_source": app.origin.digest_source,
                }),
                "forwarder_elf_sha256": gb.forwarder_elf.sha256,
                "forwarder_version": gb.forwarder_version,
                "forwarder_source_commit": gb.forwarder_source_commit,
                "cia_version": gb.cia_version,
                "pak_build_id": g.profile().pak_build_id,
                "outputs": outs,
            }),
        );
    }
    let tools = bundle.tools().ok();
    let v = json!({
        "johjoh_build": 1,
        "packager_version": env!("CARGO_PKG_VERSION"),
        "bundle_release": bundle.manifest.packager_release,
        "tools": tools.map(|t| json!({ "makerom": t.makerom.version, "bannertool": t.bannertool.version })),
        "games": games,
    });
    Ok(serde_json::to_string_pretty(&v).unwrap() + "\n")
}

/// Move staged files into place with a journal; roll back on failure.
///
/// A destination file that already has the same SHA-256 as the staged file is
/// left exactly as it is: no rename, no backup, no delete. Only a real
/// content difference is replaced, and only with the user's explicit
/// permission. Nothing outside `staged` is ever removed, so save data and
/// unrelated files are untouched.
fn commit(
    dest: &Path,
    run: &str,
    staged: &[(PlannedOutput, PathBuf)],
    hashes: &BTreeMap<String, String>,
    replace: bool,
) -> Result<(), Error> {
    let journal = dest.join(format!(".johjoh-journal-{run}.json"));
    let list: Vec<&str> = staged.iter().map(|(o, _)| o.path.as_str()).collect();
    fs::write(&journal, serde_json::to_string(&serde_json::json!({ "run": run, "outputs": list })).unwrap())?;
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let result = (|| -> Result<(), Error> {
        for (o, src) in staged {
            refuse_save_path(&o.path)?;
            let target = to_native(dest, &o.path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            if target.exists() {
                let existing = sha256_file(&target)?;
                let fresh = hashes.get(&o.path).map(String::as_str).unwrap_or("");
                // Identical bytes: keep the user's file (and its timestamps)
                // untouched rather than rewriting the same content.
                if !fresh.is_empty() && existing.eq_ignore_ascii_case(fresh) {
                    continue;
                }
                if o.kind == OutputKind::KohjohConfig {
                    // A user may have edited this file while the install ran.
                    // Never clobber that edit; abort and roll back instead.
                    let expected = o.preimage_hash.as_deref().unwrap_or("");
                    if !existing.eq_ignore_ascii_case(expected) {
                        return Err(Error::new(
                            ErrorKind::DestinationConflict,
                            format!("{} changed during the install; nothing was overwritten", o.path),
                        ));
                    }
                } else if !replace {
                    return Err(Error::new(
                        ErrorKind::DestinationConflict,
                        format!(
                            "{} already exists with different contents; tick \"Replace files johjoh made\" to replace it (johjoh never touches save data or other files)",
                            o.path
                        ),
                    ));
                }
            }
            let backup = if target.exists() {
                let mut name = target.file_name().unwrap().to_os_string();
                name.push(format!(".johjoh-old-{run}"));
                let b = target.with_file_name(name);
                fs::rename(&target, &b)?;
                Some(b)
            } else {
                None
            };
            if let Err(e) = fs::rename(src, &target) {
                if let Some(b) = &backup {
                    let _ = fs::rename(b, &target);
                }
                return Err(e.into());
            }
            done.push((target, backup));
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            for (_, b) in &done {
                if let Some(b) = b {
                    let _ = fs::remove_file(b);
                }
            }
            let _ = fs::remove_file(&journal);
            Ok(())
        }
        Err(e) => {
            for (t, b) in done.iter().rev() {
                let _ = fs::remove_file(t);
                if let Some(b) = b {
                    let _ = fs::rename(b, t);
                }
            }
            let _ = fs::remove_file(&journal);
            Err(Error::new(e.kind, format!("{e}; the destination was restored to its previous state")))
        }
    }
}

/// Verify every bundled file (tools, forwarders, banner audio) against its
/// hash. Runtime `.3dsx` files are deliberately not bundled any more.
pub fn verify_tools(bundle: &Bundle) -> Result<(), Error> {
    Tools::from_bundle(bundle)?;
    bundle.verified_ref(&bundle.manifest.banner.silence_wav)?;
    for g in Game::ALL {
        let b = bundle.game(g)?;
        for r in [&b.forwarder_elf, &b.forwarder_rsf] {
            bundle.verified_ref(r)?;
        }
    }
    Ok(())
}

/// Plan, then (unless a dry run) execute.
pub fn build(req: &BuildRequest, events: &mut dyn Events, cancel: &Cancel) -> Result<(Plan, Option<BuildReport>), Error> {
    let plan = plan(req, events, cancel)?;
    if req.dry_run {
        return Ok((plan, None));
    }
    let bundle = crate::load_bundle()?;
    let apps = crate::release::resolve_apps(&plan, events, cancel)?;
    let mut report = execute(req, &plan, &bundle, &apps, events, cancel)?;
    for a in apps.values() {
        report.warnings.push(crate::release::describe(a));
    }
    Ok((plan, Some(report)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kohjoh_config::{FieldScaleChoice, CONFIG_REL_PATH};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("johjoh-commit-test-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn output(rel: &str) -> PlannedOutput {
        PlannedOutput { path: rel.to_string(), game: None, kind: OutputKind::Pak, exists: true, estimated_size: None, preimage_hash: None }
    }

    fn managed_config(rel: &str, preimage_hash: Option<String>) -> PlannedOutput {
        PlannedOutput { path: rel.to_string(), game: None, kind: OutputKind::KohjohConfig, exists: preimage_hash.is_some(), estimated_size: None, preimage_hash }
    }

    #[test]
    fn a_build_without_a_rom_is_refused() {
        let dest = temp_dir();
        let req = BuildRequest {
            roms: Vec::new(),
            destination: dest.clone(),
            overwrite_generated: false,
            title_image: None,
            dry_run: true,
            field_scale: FieldScaleChoice::Original125,
        };
        let e = plan(&req, &mut |_: Event| {}, &Cancel::default()).unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidArguments);
        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn more_than_three_roms_are_refused() {
        let dest = temp_dir();
        let req = BuildRequest {
            roms: vec![PathBuf::from("a.nds"), PathBuf::from("b.nds"), PathBuf::from("c.nds"), PathBuf::from("d.nds")],
            destination: dest.clone(),
            overwrite_generated: false,
            title_image: None,
            dry_run: true,
            field_scale: FieldScaleChoice::Original125,
        };
        let e = plan(&req, &mut |_: Event| {}, &Cancel::default()).unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidArguments);
        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn every_normal_plan_is_complete_and_never_partial() {
        for count in 1..=3 {
            let games = &Game::ALL[..count];
            let outputs = plan_outputs(games);
            // PAK + manifest + app + CIA per game, one build record, and one
            // shared Kohjoh config (the first game in ALL is HeartGold).
            assert_eq!(outputs.len(), count * 4 + 2);
            for g in games {
                let kinds: Vec<OutputKind> = outputs.iter().filter(|o| o.game == Some(*g)).map(|o| o.kind).collect();
                assert_eq!(kinds, vec![OutputKind::Pak, OutputKind::Manifest, OutputKind::App, OutputKind::Cia]);
            }
            assert_eq!(outputs.iter().filter(|o| o.kind == OutputKind::BuildRecord).count(), 1);
            assert_eq!(outputs.iter().filter(|o| o.kind == OutputKind::KohjohConfig).count(), 1);
            assert!(outputs.iter().all(|o| o.path.starts_with("3ds/") || o.path.starts_with("cias/") || o.path == BUILD_JSON));
        }
    }

    #[test]
    fn one_config_serves_both_kohjoh_games_and_sinjoh_never_gets_one() {
        let both = plan_outputs(&[Game::HeartGold, Game::SoulSilver]);
        let configs: Vec<_> = both.iter().filter(|o| o.kind == OutputKind::KohjohConfig).collect();
        assert_eq!(configs.len(), 1);
        assert_eq!(configs[0].path, CONFIG_REL_PATH);
        assert_eq!(configs[0].game, None);

        let platinum = plan_outputs(&[Game::Platinum]);
        assert!(!platinum.iter().any(|o| o.kind == OutputKind::KohjohConfig));
        assert!(!platinum.iter().any(|o| o.path == CONFIG_REL_PATH || o.path.contains("field_scale")));

        let mixed = plan_outputs(&[Game::HeartGold, Game::Platinum]);
        assert_eq!(mixed.iter().filter(|o| o.kind == OutputKind::KohjohConfig).count(), 1);
    }

    #[test]
    fn a_changed_config_conflict_aborts_and_restores_earlier_outputs() {
        let dest = temp_dir();
        let config = dest.join("3ds/kohjoh/config.txt");
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(&config, "field_scale = 1x\n").unwrap();
        let staged_config = dest.join("staged-config.txt");
        fs::write(&staged_config, "field_scale = 2x\n").unwrap();
        let staged_pak = dest.join("staged.pak");
        fs::write(&staged_pak, b"new").unwrap();
        fs::write(dest.join("game.pak"), b"old").unwrap();

        // The plan saw `1x`; the live file has since been edited to `legacy`.
        fs::write(&config, "field_scale = legacy\n").unwrap();
        let hashes = BTreeMap::from([
            (CONFIG_REL_PATH.to_string(), sha256_file(&staged_config).unwrap()),
            ("game.pak".to_string(), sha256_file(&staged_pak).unwrap()),
        ]);
        let stale_preimage = Some(sha256_file(&dest.join("staged.pak")).unwrap()); // not the config's hash
        let staged = vec![
            (output("game.pak"), staged_pak),
            (managed_config(CONFIG_REL_PATH, stale_preimage), staged_config),
        ];
        let e = commit(&dest, "test", &staged, &hashes, true).unwrap_err();
        assert_eq!(e.kind, ErrorKind::DestinationConflict);
        assert_eq!(fs::read(dest.join("game.pak")).unwrap(), b"old");
        assert_eq!(fs::read_to_string(&config).unwrap(), "field_scale = legacy\n");
        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn identical_files_are_left_untouched_and_different_ones_replaced() {
        let dest = temp_dir();
        fs::write(dest.join("same.pak"), b"same").unwrap();
        let staged_same = dest.join("staged-same.pak");
        fs::write(&staged_same, b"same").unwrap();
        fs::write(dest.join("diff.pak"), b"old").unwrap();
        let staged_diff = dest.join("staged-diff.pak");
        fs::write(&staged_diff, b"new").unwrap();
        let hashes = BTreeMap::from([
            ("same.pak".to_string(), sha256_file(&staged_same).unwrap()),
            ("diff.pak".to_string(), sha256_file(&staged_diff).unwrap()),
        ]);
        let staged = vec![(output("same.pak"), staged_same), (output("diff.pak"), staged_diff)];
        commit(&dest, "test", &staged, &hashes, true).unwrap();
        assert_eq!(fs::read(dest.join("same.pak")).unwrap(), b"same");
        assert_eq!(fs::read(dest.join("diff.pak")).unwrap(), b"new");
        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn different_file_is_refused_without_permission() {
        let dest = temp_dir();
        fs::write(dest.join("diff.pak"), b"old").unwrap();
        let staged = dest.join("staged-diff.pak");
        fs::write(&staged, b"new").unwrap();
        let hashes = BTreeMap::from([("diff.pak".to_string(), sha256_file(&staged).unwrap())]);
        let staged = vec![(output("diff.pak"), staged)];
        let e = commit(&dest, "test", &staged, &hashes, false).unwrap_err();
        assert_eq!(e.kind, ErrorKind::DestinationConflict);
        assert_eq!(fs::read(dest.join("diff.pak")).unwrap(), b"old");
        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn save_paths_are_refused() {
        let dest = temp_dir();
        let staged = dest.join("staged.sav");
        fs::write(&staged, b"progress").unwrap();
        let hashes = BTreeMap::from([("save/heartgold.sav".to_string(), sha256_file(&staged).unwrap())]);
        let staged = vec![(output("save/heartgold.sav"), staged)];
        let e = commit(&dest, "test", &staged, &hashes, true).unwrap_err();
        assert_eq!(e.kind, ErrorKind::DestinationConflict);
        let _ = fs::remove_dir_all(&dest);
    }
}
