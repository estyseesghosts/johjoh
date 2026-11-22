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
use johjoh_profiles::Game;
use johjoh_rom::{nitrofs, VerifiedRom};

use crate::art::{self, ForwarderArt};
use crate::{App, ArtMode, BuildRequest, Cancel, Error, ErrorKind, Event, Events, Layout, PackageKind, Stage};

pub const BUILD_JSON: &str = "johjoh-build.json";

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OutputKind {
    Pak,
    Manifest,
    App,
    Cia,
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
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub roms: Vec<VerifiedRom>,
    pub games_without_rom: Vec<Game>,
    pub outputs: Vec<PlannedOutput>,
    pub destination: PathBuf,
}

impl Plan {
    pub fn conflicts(&self) -> Vec<&PlannedOutput> {
        self.outputs.iter().filter(|o| o.exists && o.kind != OutputKind::BuildRecord).collect()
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

pub(crate) fn ev(events: &mut dyn Events, game: Option<Game>, stage: Stage, done: u64, total: Option<u64>, note: impl Into<String>) {
    events.emit(Event { game, stage, done, total, note: note.into() });
}

fn invalid(m: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidArguments, m)
}

fn rel_paths(game: Game, layout: Layout) -> (String, String, String, String) {
    let p = game.profile();
    let cia = match layout {
        Layout::SdRoot => format!("cias/{}", p.cia_name),
        Layout::Flat => p.cia_name.to_string(),
    };
    (
        format!("{}/{}.pak", p.sd_data_dir, p.pak_stem),
        format!("{}/{}.manifest.json", p.sd_data_dir, p.pak_stem),
        format!("3ds/{}", p.app_3dsx_name),
        cia,
    )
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
    if req.roms.is_empty() && req.games_without_rom.is_empty() {
        return Err(invalid("no ROM was given (a ROM-free build needs --game and programmer art)"));
    }
    if !req.games_without_rom.is_empty() {
        if req.art != ArtMode::Programmer {
            return Err(invalid(
                "original artwork comes from your ROM: give the ROM, or choose programmer art for a ROM-free forwarder CIA",
            ));
        }
        if req.kind != PackageKind::Cia {
            return Err(invalid("without a ROM only a forwarder CIA can be built; game data needs your verified ROM"));
        }
    }
    if req.title_image.is_some() && req.art != ArtMode::Original {
        return Err(invalid("--title-image only applies to original artwork"));
    }
    if req.kind == PackageKind::Data && req.layout == Layout::Flat {
        return Err(invalid("game data is laid out as an SD card tree"));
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
    let mut games: Vec<Game> = roms.iter().map(|r| r.game).chain(req.games_without_rom.iter().copied()).collect();
    games.sort();
    if games.windows(2).any(|w| w[0] == w[1]) {
        return Err(invalid("the same game was given twice"));
    }

    let dest = &req.destination;
    // Outputs must never alias a source ROM.
    let rom_paths: Vec<PathBuf> = roms.iter().filter_map(|r| r.path.canonicalize().ok()).collect();
    let mut outputs = Vec::new();
    let mut push = |path: String, game: Option<Game>, kind: OutputKind, size: Option<u64>| {
        let native = to_native(dest, &path);
        outputs.push(PlannedOutput { exists: native.exists() || is_link(&native), path, game, kind, estimated_size: size });
    };
    for rom in &roms {
        let (pak, manifest, app, cia) = rel_paths(rom.game, req.layout);
        if matches!(req.kind, PackageKind::Full | PackageKind::Data) {
            push(pak, Some(rom.game), OutputKind::Pak, Some(rom.length));
            push(manifest, Some(rom.game), OutputKind::Manifest, Some(64 << 10));
        }
        if req.kind == PackageKind::Full {
            push(app, Some(rom.game), OutputKind::App, Some(6 << 20));
        }
        if matches!(req.kind, PackageKind::Full | PackageKind::Cia) {
            push(cia, Some(rom.game), OutputKind::Cia, Some(512 << 10));
        }
    }
    for &g in &req.games_without_rom {
        push(rel_paths(g, req.layout).3, Some(g), OutputKind::Cia, Some(512 << 10));
    }
    if req.layout == Layout::SdRoot {
        push(BUILD_JSON.into(), None, OutputKind::BuildRecord, Some(4 << 10));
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
    let plan = Plan { roms, games_without_rom: req.games_without_rom.clone(), outputs, destination: dest.clone() };
    if !req.overwrite_generated {
        let c = plan.conflicts();
        if !c.is_empty() {
            let list: Vec<&str> = c.iter().map(|o| o.path.as_str()).collect();
            return Err(Error::new(
                ErrorKind::DestinationConflict,
                format!(
                    "these files already exist at the destination: {}. Re-run with --overwrite-generated (or tick \"Replace files johjoh made\"); johjoh only replaces a file when its contents differ, and never touches saves or other files",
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

    // 1. Forwarder art first: it is the most likely failure, and cheap.
    let needs_cia = plan.outputs.iter().any(|o| o.kind == OutputKind::Cia);
    let mut arts: BTreeMap<Game, ForwarderArt> = BTreeMap::new();
    if needs_cia {
        for rom in &plan.roms {
            check_cancel(cancel)?;
            ev(events, Some(rom.game), Stage::ReadBanner, 0, None, "reading the icon and titles");
            let a = match req.art {
                ArtMode::Programmer => art::programmer(bundle, rom.game)?,
                ArtMode::Original => {
                    ev(events, Some(rom.game), Stage::ComposeTitle, 0, None, "composing the title screen and its 3D banner");
                    art::original(rom, req.title_image.as_deref())?
                }
            };
            if a.origin == "user_override" {
                warnings.push(format!("{}: the banner is your own --title-image, not the composed title screen", rom.game));
            }
            arts.insert(rom.game, a);
        }
        for &g in &plan.games_without_rom {
            arts.insert(g, art::programmer(bundle, g)?);
        }
    }
    let tools = if needs_cia { Some(Tools::from_bundle(bundle)?) } else { None };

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
                build_cia(bundle, tools.as_ref().unwrap(), g, a, &staging, &target, events, cancel)?;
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
        let text = build_record(req, plan, bundle, apps, &arts, &outputs, &to_native(dest, BUILD_JSON));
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
    req: &BuildRequest,
    plan: &Plan,
    bundle: &Bundle,
    apps: &BTreeMap<Game, App>,
    arts: &BTreeMap<Game, ForwarderArt>,
    outputs: &[WrittenOutput],
    existing: &Path,
) -> String {
    use serde_json::{json, Map, Value};
    // Merge with a previous johjoh record so building games one at a time
    // into the same SD card keeps every game's entry.
    let mut games: Map<String, Value> = fs::read_to_string(existing)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v.get("johjoh_build").is_some())
        .and_then(|v| v.get("games").and_then(|g| g.as_object().cloned()))
        .unwrap_or_default();
    let all_games: Vec<Game> = plan.roms.iter().map(|r| r.game).chain(plan.games_without_rom.iter().copied()).collect();
    for g in all_games {
        let rom = plan.roms.iter().find(|r| r.game == g);
        let gb = bundle.game(g).ok();
        // Keep earlier outputs this run did not rewrite (e.g. a data-only
        // rebuild must not forget the CIA already on the card). Each output
        // carries its own provenance because a game's outputs can come from
        // different runs.
        let mut outs: Map<String, Value> = games
            .get(g.key())
            .and_then(|v| v.get("outputs"))
            .and_then(|o| o.as_object().cloned())
            .unwrap_or_default();
        for o in outputs.iter().filter(|o| o.game == Some(g)) {
            let mut entry = json!({
                "sha256": o.sha256,
                "size": o.size,
                "rom_sha1": rom.map(|r| r.sha1_hex()),
                "port_version": apps.get(&g).map(|a| a.version.clone()).or_else(|| gb.map(|b| b.port_version.clone())),
            });
            if o.kind == OutputKind::Cia {
                entry["art"] = json!(arts.get(&g).map(|a| a.origin));
            }
            outs.insert(o.path.clone(), entry);
        }
        games.insert(
            g.key().into(),
            json!({
                "rom_sha1": rom.map(|r| r.sha1_hex()),
                "rom": rom.map(|r| r.identity.label),
                "kind": req.kind,
                "art": arts.get(&g).map(|a| a.origin),
                "port_version": apps.get(&g).map(|a| a.version.clone()).or_else(|| gb.map(|b| b.port_version.clone())),
                "port_commit": gb.map(|b| b.source_commit.clone()),
                "app_3dsx_sha256": apps.get(&g).map(|a| a.sha256.clone()).or_else(|| gb.map(|b| b.app_3dsx.sha256.clone())),
                "app_source": apps.get(&g).map(|a| match &a.origin {
                    crate::AppOrigin::Latest { repo, tag, url, digest_source } => json!({"kind": a.origin.record(), "repo": repo, "tag": tag, "url": url, "digest_source": digest_source}),
                    o => json!({"kind": o.record()}),
                }),
                "forwarder_elf_sha256": gb.map(|b| b.forwarder_elf.sha256.clone()),
                "cia_version": gb.map(|b| b.cia_version),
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
    serde_json::to_string_pretty(&v).unwrap() + "\n"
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
                if !replace {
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

/// Verify every bundled file (tools, forwarders, apps, art) against its hash.
pub fn verify_tools(bundle: &Bundle) -> Result<(), Error> {
    Tools::from_bundle(bundle)?;
    bundle.verified_ref(&bundle.manifest.banner.silence_wav)?;
    for g in Game::ALL {
        let b = bundle.game(g)?;
        for r in [&b.forwarder_elf, &b.forwarder_rsf, &b.app_3dsx, &b.generic_icon, &b.generic_banner] {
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
    let apps = crate::release::resolve_apps(req, &plan, &bundle, events, cancel)?;
    let mut report = execute(req, &plan, &bundle, &apps, events, cancel)?;
    for a in apps.values().filter(|a| a.origin != crate::AppOrigin::Bundled) {
        report.warnings.push(format!(
            "{}: {} is from {} {}",
            a.game.key(),
            a.game.profile().app_3dsx_name,
            a.origin.record(),
            a.version
        ));
    }
    Ok((plan, Some(report)))
}

#[cfg(test)]
mod tests {
    use super::*;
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
        PlannedOutput { path: rel.to_string(), game: None, kind: OutputKind::Pak, exists: true, estimated_size: None }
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
