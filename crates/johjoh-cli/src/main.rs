//! `johjoh`: package your own HeartGold, SoulSilver or Platinum dump for
//! Kohjoh/Sinjoh. Headless; see docs/09 for the contract.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand, ValueEnum};
use johjoh_core::build::{BuildReport, Plan};
use johjoh_core::{ArtMode, BuildRequest, Cancel, Error, ErrorKind, Event, Game, Layout, PackageKind, Stage};

const SCHEMA: u32 = 1;

#[derive(Parser)]
#[command(name = "johjoh", version, about = "Package your own HeartGold, SoulSilver or Platinum dump for Kohjoh/Sinjoh: game data, .3dsx and HOME Menu forwarder CIA.")]
struct Cli {
    /// Machine-readable JSON lines on stdout (errors as JSON on stderr).
    #[arg(long, global = true)]
    json: bool,
    /// Only warnings and final paths.
    #[arg(long, short, global = true)]
    quiet: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Clone, Copy, ValueEnum)]
enum ArtArg {
    /// Icon, localized title and title-screen art from your ROM.
    Original,
    /// Kohjoh/Sinjoh's own programmer art.
    Programmer,
}

#[derive(Clone, Copy, ValueEnum)]
enum KindArg {
    /// .pak + manifest + .3dsx + forwarder CIA.
    Full,
    /// .pak + manifest only.
    Data,
    /// Forwarder CIA only.
    Cia,
}

#[derive(Args)]
struct Common {
    #[arg(long, value_enum, default_value = "original")]
    art: ArtArg,
    /// Replace files johjoh generated before (never saves or other files).
    #[arg(long)]
    overwrite_generated: bool,
    /// Advanced: use your own 256x128 (or 256x192) PNG as the banner.
    #[arg(long, value_name = "PNG")]
    title_image: Option<PathBuf>,
    /// Show what would be written; write nothing and run no tools.
    #[arg(long)]
    dry_run: bool,
}

#[derive(Subcommand)]
enum Cmd {
    /// Identify a ROM and show its metadata (read-only).
    Inspect { rom: PathBuf },
    /// Show exactly what `build` would write (read-only).
    Plan {
        #[arg(required = true)]
        roms: Vec<PathBuf>,
        #[arg(long, value_enum, default_value = "full")]
        kind: KindArg,
        #[arg(long, value_enum, default_value = "original")]
        art: ArtArg,
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
    },
    /// Build an SD-card tree (data, programs, forwarder CIAs).
    Build {
        #[arg(required = true)]
        roms: Vec<PathBuf>,
        #[arg(long, value_enum, default_value = "full")]
        kind: KindArg,
        /// Output folder laid out like an SD card.
        #[arg(long, value_name = "DIR", conflicts_with = "sd_root", required_unless_present = "sd_root")]
        out: Option<PathBuf>,
        /// A mounted SD card's root (e.g. E:\).
        #[arg(long, value_name = "DIR")]
        sd_root: Option<PathBuf>,
        #[command(flatten)]
        common: Common,
    },
    /// Build only forwarder CIA(s) into a folder.
    Forwarder {
        /// Your ROM (needed for original art).
        #[arg(long, conflicts_with = "game", required_unless_present = "game")]
        rom: Vec<PathBuf>,
        /// Game for a ROM-free programmer-art CIA: heartgold, soulsilver, platinum.
        #[arg(long)]
        game: Vec<String>,
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
        #[command(flatten)]
        common: Common,
    },
    /// Re-check a package against its johjoh-build.json (read-only).
    Verify { dir: PathBuf },
    /// Diagnostics: inventory the title-screen archive (no images are written).
    RenderTitle {
        rom: PathBuf,
    },
    /// Show the bundled tools and forwarder releases, verifying their hashes.
    Bundle,
}

struct Out {
    json: bool,
    quiet: bool,
    last_pct: Option<(Stage, u64)>,
}

impl Out {
    fn line(&self, value: serde_json::Value) {
        let mut o = std::io::stdout().lock();
        let _ = writeln!(o, "{value}");
    }

    fn event(&mut self, e: Event) {
        if self.json {
            self.line(serde_json::json!({ "schema": SCHEMA, "type": "event", "event": e }));
            return;
        }
        if self.quiet {
            return;
        }
        let game = e.game.map(|g| format!("[{}] ", g.key())).unwrap_or_default();
        if !e.note.is_empty() {
            eprintln!("{game}{}", e.note);
        }
        if let (Some(total), true) = (e.total, matches!(e.stage, Stage::WritePak)) {
            if total > 0 && e.note.is_empty() {
                let pct = e.done * 100 / total;
                let step = pct / 10 * 10;
                if self.last_pct != Some((e.stage, step)) {
                    self.last_pct = Some((e.stage, step));
                    eprintln!("{game}  {step}%");
                }
            }
        }
    }

    fn error(&self, e: &Error) {
        if self.json {
            let v = serde_json::json!({ "schema": SCHEMA, "type": "error", "kind": e.kind, "message": e.message });
            eprintln!("{v}");
        } else {
            eprintln!("error: {}", e.message);
        }
    }
}

fn kind(k: KindArg) -> PackageKind {
    match k {
        KindArg::Full => PackageKind::Full,
        KindArg::Data => PackageKind::Data,
        KindArg::Cia => PackageKind::Cia,
    }
}

fn art(a: ArtArg) -> ArtMode {
    match a {
        ArtArg::Original => ArtMode::Original,
        ArtArg::Programmer => ArtMode::Programmer,
    }
}

fn print_plan(out: &Out, plan: &Plan, dry_run: bool) {
    if out.json {
        out.line(serde_json::json!({
            "schema": SCHEMA, "type": "plan", "dry_run": dry_run,
            "outputs": plan.outputs, "estimated_bytes": plan.estimated_bytes(),
        }));
        return;
    }
    println!("Destination: {}", plan.destination.display());
    for o in &plan.outputs {
        let flag = if o.exists { "  (exists; would be replaced)" } else { "" };
        println!("  {}{flag}", o.path);
    }
    println!("About {} MiB.", plan.estimated_bytes() >> 20);
}

fn print_report(out: &Out, r: &BuildReport) {
    if out.json {
        out.line(serde_json::json!({ "schema": SCHEMA, "type": "result", "report": r }));
        return;
    }
    for w in &r.warnings {
        eprintln!("warning: {w}");
    }
    println!("Wrote to {}:", r.destination.display());
    for o in &r.outputs {
        println!("  {}", o.path);
    }
    if r.outputs.iter().any(|o| o.path.ends_with(".cia")) && !out.quiet {
        println!(
            "\nThe .cia is a HOME Menu forwarder: install it with FBI on a 3DS running Luma3DS. It launches the matching .3dsx \
             from /3ds/ and needs the game data in place; it is not a self-contained game. Do not share files made from your ROM."
        );
    }
}

fn run(cli: Cli, out: &mut Out) -> Result<(), Error> {
    let cancel = Cancel::default();
    match cli.cmd {
        Cmd::Inspect { rom } => {
            let v = johjoh_core::inspect::verify(&rom, &mut |e: Event| out.event(e), &cancel)?;
            let i = johjoh_core::inspect::describe(&v)?;
            if out.json {
                out.line(serde_json::json!({ "schema": SCHEMA, "type": "inspection", "inspection": i }));
            } else {
                println!("{} (verified)", i.rom);
                println!("  SHA-1        {}", i.sha1);
                println!("  header       {} {} maker {}", i.header_title, i.game_code.as_deref().unwrap_or("?"), i.maker_code);
                println!("  game data    {} files ({} overlays), {} MiB -> build ID {}", i.pak_files, i.pak_overlays, i.pak_bytes >> 20, i.pak_build_id);
                match (&i.banner_version, &i.banner_error) {
                    (Some(v), _) => {
                        println!("  banner       version {v}");
                        for t in &i.titles {
                            println!("    {:<9} {}", t.language, t.title);
                        }
                        println!("  publisher    {}", i.publisher);
                    }
                    (None, Some(e)) => println!("  banner       {e}"),
                    _ => {}
                }
                if let Some(m) = i.title_archive_members {
                    println!("  title scene  archive found ({m} members)");
                }
            }
            Ok(())
        }
        Cmd::Plan { roms, kind: k, art: a, out: dest } => {
            let req = BuildRequest {
                roms,
                games_without_rom: vec![],
                art: art(a),
                kind: kind(k),
                layout: Layout::SdRoot,
                destination: dest,
                overwrite_generated: true, // show conflicts rather than failing
                title_image: None,
                dry_run: true,
            };
            let plan = johjoh_core::build::plan(&req, &mut |e: Event| out.event(e), &cancel)?;
            print_plan(out, &plan, true);
            Ok(())
        }
        Cmd::Build { roms, kind: k, out: dest, sd_root, common } => {
            let req = BuildRequest {
                roms,
                games_without_rom: vec![],
                art: art(common.art),
                kind: kind(k),
                layout: Layout::SdRoot,
                destination: dest.or(sd_root).unwrap(),
                overwrite_generated: common.overwrite_generated,
                title_image: common.title_image,
                dry_run: common.dry_run,
            };
            let (plan, report) = johjoh_core::build::build(&req, &mut |e: Event| out.event(e), &cancel)?;
            match report {
                Some(r) => print_report(out, &r),
                None => print_plan(out, &plan, true),
            }
            Ok(())
        }
        Cmd::Forwarder { rom, game, out: dest, common } => {
            let mut games = Vec::new();
            for g in &game {
                games.push(Game::from_key(g).ok_or_else(|| {
                    Error::new(ErrorKind::InvalidArguments, format!("unknown game {g:?}: use heartgold, soulsilver or platinum"))
                })?);
            }
            let req = BuildRequest {
                roms: rom,
                games_without_rom: games,
                art: art(common.art),
                kind: PackageKind::Cia,
                layout: Layout::Flat,
                destination: dest,
                overwrite_generated: common.overwrite_generated,
                title_image: common.title_image,
                dry_run: common.dry_run,
            };
            let (plan, report) = johjoh_core::build::build(&req, &mut |e: Event| out.event(e), &cancel)?;
            match report {
                Some(r) => print_report(out, &r),
                None => print_plan(out, &plan, true),
            }
            Ok(())
        }
        Cmd::Verify { dir } => {
            let checks = johjoh_core::verify::verify_package(&dir)?;
            let failed = checks.iter().filter(|c| !c.ok).count();
            if out.json {
                out.line(serde_json::json!({ "schema": SCHEMA, "type": "verify", "checks": checks }));
            } else {
                for c in &checks {
                    println!("  {} {}  {}", if c.ok { "ok  " } else { "FAIL" }, c.path, c.detail);
                }
            }
            if failed > 0 {
                return Err(Error::new(ErrorKind::Verification, format!("{failed} of {} checks failed", checks.len())));
            }
            Ok(())
        }
        Cmd::RenderTitle { rom } => {
            let v = johjoh_core::inspect::verify(&rom, &mut |e: Event| out.event(e), &cancel)?;
            let members = johjoh_art::scene::inventory(&v)?;
            if out.json {
                let m: Vec<_> = members
                    .iter()
                    .map(|m| serde_json::json!({ "index": m.index, "size": m.size, "magic": m.magic, "compressed": m.compressed }))
                    .collect();
                out.line(serde_json::json!({ "schema": SCHEMA, "type": "title-inventory", "archive": johjoh_art::scene::title_narc_path(v.game), "members": m }));
            } else {
                println!("{} title archive {} ({} members):", v.game, johjoh_art::scene::title_narc_path(v.game), members.len());
                for m in &members {
                    let t = m.magic.clone().or(m.compressed.map(|c| format!("LZ{c:02X}"))).unwrap_or_else(|| "?".into());
                    println!("  {:>3}  {:<6} {:>8} bytes", m.index, t, m.size);
                }
                println!("\nTitle-scene rendering is not implemented yet; no images were written.");
            }
            Ok(())
        }
        Cmd::Bundle => {
            let b = johjoh_core::load_bundle()?;
            let t = b.tools()?;
            let tools = johjoh_core::build::verify_tools(&b);
            if out.json {
                out.line(serde_json::json!({ "schema": SCHEMA, "type": "bundle", "root": b.root, "ok": tools.is_ok() }));
            } else {
                println!("Bundle {} at {}", b.manifest.packager_release, b.root.display());
                println!("  makerom {}  ({})", t.makerom.version, t.makerom.commit);
                println!("  bannertool {}  ({})", t.bannertool.version, t.bannertool.commit);
                for (k, g) in &b.manifest.games {
                    println!("  {k}: port {} @ {}  CIA {:?}", g.port_version, &g.source_commit[..g.source_commit.len().min(12)], g.cia_version);
                }
            }
            tools?;
            if !out.json {
                println!("All bundled files match their recorded SHA-256.");
            }
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let mut out = Out { json: cli.json, quiet: cli.quiet, last_pct: None };
    match run(cli, &mut out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            out.error(&e);
            ExitCode::from(e.kind.exit_code() as u8)
        }
    }
}
