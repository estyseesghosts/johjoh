//! `Johjoh` state and actions. All validation and filesystem work lives in
//! `johjoh-core`; this module only owns display state and dispatches jobs.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    div, prelude::*, px, AnyWindowHandle, App, Context, Entity, FocusHandle, Image, ImageFormat,
    PathPromptOptions, Render, Window,
};
use johjoh_core::build::BuildReport;
use johjoh_core::inspect::Inspection;
use johjoh_core::{BuildRequest, Cancel, ErrorKind, Event, FieldScaleChoice, Game, Stage};
use silvestris::command::CommandRegistry;
use silvestris::controls::{Alert, AlertButton, AlertRole};
use silvestris::convert::hsla;
use silvestris::core::command::CommandDescriptor;
use silvestris::ActiveTheme;

use johjoh_profiles::Port;

use crate::artwork::composite::{self, CartridgeComposite};
use crate::artwork::BrushedMetalSurface;
use crate::{commands, worker, FocusNext, FocusPrevious};

const MAX_LOG: usize = 500;
/// One rack, one install, at most three concurrent verification candidates.
pub const MAX_ROMS: usize = 3;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page {
    Install,
    Log,
}

pub enum RomState {
    Checking(Option<f32>),
    Verified(Box<Inspection>),
    Failed,
}

pub struct RomRow {
    pub id: u64,
    pub path: PathBuf,
    pub state: RomState,
    pub cancel: Cancel,
}

pub struct Running {
    pub cancel: Cancel,
    pub latest: Option<Event>,
    pub cancelling: bool,
    /// The owner window handle, used only for the rare overwrite sheet.
    pub owner: AnyWindowHandle,
}

pub enum Outcome {
    Built(BuildReport),
    Failed { kind: ErrorKind, message: String },
    Cancelled,
}

pub struct Johjoh {
    pub focus: FocusHandle,
    pub registry: Entity<CommandRegistry>,
    pub roms: Vec<RomRow>,
    pub next_id: u64,
    pub destination: Option<PathBuf>,
    pub page: Page,
    pub running: Option<Running>,
    pub outcome: Option<Outcome>,
    pub log: VecDeque<String>,
    /// Three independent, cached cartridge composites keyed by row id.
    pub composites: CartridgeComposite,
    /// The SD SVG composited with the current destination name.
    pub sd_image: Arc<Image>,
    /// The one ordinary user option; captured when Install is pressed.
    pub field_scale: FieldScaleChoice,
}

/// How the one display option is presented. Only Kohjoh games get a real
/// selector; Sinjoh alone gets a readable sentence instead of a dead control.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScalePresentation {
    NoGames,
    Kohjoh,
    Mixed,
    SinjohOnly,
}

pub struct ScaleAvailability {
    pub enabled: bool,
    pub presentation: ScalePresentation,
    /// Only the mixed case has one short secondary line.
    pub note: Option<&'static str>,
}

impl Johjoh {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Johjoh {
            focus,
            registry: commands::registry(cx),
            roms: Vec::new(),
            next_id: 0,
            destination: None,
            page: Page::Install,
            running: None,
            outcome: None,
            log: VecDeque::new(),
            composites: CartridgeComposite::new(),
            sd_image: Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                composite::sd_card_svg("Choose SD Card…").expect("authored SD hook"),
            )),
            field_scale: FieldScaleChoice::Original125,
        }
    }

    /// Register the two page commands once the root entity exists, then
    /// publish the initial checked state. Handlers capture the root entity so
    /// toolbar, keyboard and menu activation all share one code path.
    pub fn register_commands(&mut self, cx: &mut Context<Self>) {
        let root = cx.entity();
        let install = CommandDescriptor::radio(commands::VIEW_INSTALL, "Install", "view", true);
        let log = CommandDescriptor::radio(commands::VIEW_LOG, "Log", "view", false);
        self.registry.update(cx, |registry, cx| {
            let r = root.clone();
            let _ = registry.register(
                install,
                move |_, _, cx| {
                    r.update(cx, |this, cx| this.set_page(Page::Install, cx));
                },
                cx,
            );
            let r = root.clone();
            let _ = registry.register(
                log,
                move |_, _, cx| {
                    r.update(cx, |this, cx| this.set_page(Page::Log, cx));
                },
                cx,
            );
        });
        self.publish_commands(cx);
    }

    fn publish_commands(&self, cx: &mut Context<Self>) {
        let install = self.page == Page::Install;
        let log = self.page == Page::Log;
        self.registry.update(cx, |registry, cx| {
            let _ = registry.publish(
                CommandDescriptor::radio(commands::VIEW_INSTALL, "Install", "view", install),
                cx,
            );
            let _ = registry.publish(
                CommandDescriptor::radio(commands::VIEW_LOG, "Log", "view", log),
                cx,
            );
        });
    }

    pub fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page == page {
            return; // clicking an already selected page does nothing
        }
        self.page = page;
        self.publish_commands(cx);
        cx.notify();
    }

    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// Derive availability from verified inspection/port data, never from a
    /// filename. One selector governs both HG and SS; Sinjoh has no scaling.
    pub fn scale_availability(&self) -> ScaleAvailability {
        scale_availability_for(self.verified().map(|(_, i)| i.game), self.busy())
    }

    pub fn set_field_scale(&mut self, choice: FieldScaleChoice, cx: &mut Context<Self>) {
        if !self.scale_availability().enabled || self.field_scale == choice {
            return;
        }
        self.field_scale = choice;
        self.outcome = None;
        cx.notify();
    }

    pub fn verified(&self) -> impl Iterator<Item = (&RomRow, &Inspection)> {
        self.roms.iter().filter_map(|r| match &r.state {
            RomState::Verified(i) => Some((r, i.as_ref())),
            _ => None,
        })
    }

    /// Why Install is disabled, or `None` when it can run.
    pub fn blocker(&self) -> Option<&'static str> {
        if self.busy() {
            return Some("Installing…");
        }
        if self
            .roms
            .iter()
            .any(|r| matches!(r.state, RomState::Checking(_)))
        {
            return Some("Waiting for the ROM check to finish.");
        }
        if self
            .roms
            .iter()
            .any(|r| matches!(r.state, RomState::Failed))
        {
            return Some("Remove the ROM that failed its check.");
        }
        if self.verified().next().is_none() {
            return Some("Add a game.");
        }
        if self.destination.is_none() {
            return Some("Choose an SD card.");
        }
        None
    }

    fn push_log(&mut self, line: impl Into<String>) {
        self.log.push_back(line.into());
        while self.log.len() > MAX_LOG {
            self.log.pop_front();
        }
    }

    // ---- Inputs ------------------------------------------------------------

    /// The single path for both native-picker selection and external drops.
    pub fn add_roms(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        let mut free = MAX_ROMS.saturating_sub(self.roms.len());
        for path in paths {
            if free == 0 {
                self.push_log(format!("At most {MAX_ROMS} games can be checked at once."));
                break;
            }
            if path.is_dir()
                || !path
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .ends_with(".nds")
            {
                continue;
            }
            if self.roms.iter().any(|r| r.path == path) {
                continue;
            }
            free -= 1;
            let id = self.next_id;
            self.next_id += 1;
            let work_path = path.clone();
            let cancel = worker::run(
                cx,
                "verify",
                move |events, cancel| {
                    let rom = johjoh_core::inspect::verify(&work_path, events, cancel)?;
                    johjoh_core::inspect::describe(&rom)
                },
                move |view: &mut Johjoh, msg, _| view.rom_message(id, msg),
            );
            let name = file_name(&path);
            self.roms.push(RomRow {
                id,
                path,
                state: RomState::Checking(None),
                cancel,
            });
            self.push_log(format!("Checking {name}"));
        }
        self.outcome = None;
        cx.notify();
    }

    fn rom_message(&mut self, id: u64, msg: worker::Msg<Result<Inspection, johjoh_core::Error>>) {
        let Some(pos) = self.roms.iter().position(|r| r.id == id) else {
            return;
        };
        match msg {
            worker::Msg::Progress(e) => self.roms[pos].state = RomState::Checking(fraction(&e)),
            worker::Msg::Done(Ok(info)) => {
                // The compositor NN-scales the authentic 32x32 icon and
                // caches the result under this verified row's identity.
                if let Some(icon) = info.icon.as_ref() {
                    self.composites.compose(id, icon);
                }
                let game = info.game;
                let label = format!("{} · {} verified", file_name(&self.roms[pos].path), game);
                self.push_log(label);
                self.roms[pos].state = RomState::Verified(Box::new(info));
                // A newly verified ROM replaces the older row for the same
                // game, and its stale composite is invalidated with it.
                let replaced: Vec<u64> = self
                    .roms
                    .iter()
                    .filter(|r| {
                        r.id != id && matches!(&r.state, RomState::Verified(i) if i.game == game)
                    })
                    .map(|r| r.id)
                    .collect();
                for old in replaced {
                    self.composites.invalidate(old);
                }
                self.roms.retain(|r| {
                    r.id == id || !matches!(&r.state, RomState::Verified(i) if i.game == game)
                });
            }
            worker::Msg::Done(Err(e)) => {
                self.push_log(format!(
                    "{}: {}",
                    file_name(&self.roms[pos].path),
                    e.message
                ));
                self.roms[pos].state = RomState::Failed;
            }
            worker::Msg::Lost => {
                self.push_log("the ROM check stopped unexpectedly".to_string());
                self.roms[pos].state = RomState::Failed;
            }
        }
    }

    pub fn remove_rom(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        if let Some(r) = self.roms.iter().find(|r| r.id == id) {
            r.cancel.cancel();
        }
        self.roms.retain(|r| r.id != id);
        let live: Vec<u64> = self.roms.iter().map(|r| r.id).collect();
        self.composites.retain(&live);
        cx.notify();
    }

    pub fn set_destination(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        self.destination = Some(path.clone());
        // Keep verified ROMs and scale choice; clear stale outcomes only.
        self.outcome = None;
        if let Some(bytes) = composite::sd_card_svg(&file_name(&path)) {
            self.sd_image = Arc::new(Image::from_bytes(ImageFormat::Svg, bytes));
        }
        // The full path stays available in Log; the appliance view only shows
        // the destination name composited on the SD card.
        self.push_log(format!("Destination: {}", path.display()));
        cx.notify();
    }

    /// GPUI's native multi-file dialog. The returned paths still go through
    /// the one validation path in `add_roms()`; the pinned open-dialog API has
    /// no extension filter, so `.nds` is enforced there instead.
    pub fn browse_roms(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }

        let root = cx.entity();
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Choose Game ROMs".into()),
        });

        window
            .spawn(cx, async move |cx| {
                let paths = match paths.await {
                    Ok(Ok(Some(paths))) => paths,
                    Ok(Ok(None)) => return,
                    Ok(Err(error)) => {
                        root.update(cx, |this, cx| {
                            this.push_log(format!("Couldn’t open the file picker: {error:#}"));
                            cx.notify();
                        });
                        return;
                    }
                    Err(_) => return,
                };

                root.update(cx, |this, cx| {
                    this.add_roms(paths, cx);
                });
            })
            .detach();
    }

    /// GPUI's native single-directory dialog. `set_destination()` stays the
    /// state boundary; the native open dialog cannot set an initial directory.
    pub fn browse_destination(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }

        let root = cx.entity();
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose SD Card or Folder".into()),
        });

        window
            .spawn(cx, async move |cx| {
                let mut paths = match paths.await {
                    Ok(Ok(Some(paths))) => paths,
                    Ok(Ok(None)) => return,
                    Ok(Err(error)) => {
                        root.update(cx, |this, cx| {
                            this.push_log(format!("Couldn’t open the folder picker: {error:#}"));
                            cx.notify();
                        });
                        return;
                    }
                    Err(_) => return,
                };

                let Some(path) = paths.pop() else {
                    return;
                };

                root.update(cx, |this, cx| {
                    this.set_destination(path, cx);
                });
            })
            .detach();
    }

    /// GPUI's native save dialog, with a home/current initial directory. The
    /// log text is captured now so the async task never reads the entity.
    #[allow(deprecated)]
    pub fn save_log(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = cx.entity();

        let directory = std::env::home_dir()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default();

        let text = self
            .log
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";

        let path = cx.prompt_for_new_path(&directory, Some("johjoh-log.txt"));

        window
            .spawn(cx, async move |cx| {
                let mut path = match path.await {
                    Ok(Ok(Some(path))) => path,
                    Ok(Ok(None)) => return,
                    Ok(Err(error)) => {
                        root.update(cx, |this, cx| {
                            this.push_log(format!("Couldn’t open the save dialog: {error:#}"));
                            cx.notify();
                        });
                        return;
                    }
                    Err(_) => return,
                };

                if path.extension().is_none() {
                    path.set_extension("txt");
                }

                let write_path = path.clone();
                let result = cx
                    .background_spawn(async move { std::fs::write(&write_path, text) })
                    .await;

                if let Err(error) = result {
                    root.update(cx, |this, cx| {
                        this.push_log(format!(
                            "Couldn’t save the log to {}: {error}",
                            path.display()
                        ));
                        cx.notify();
                    });
                }
            })
            .detach();
    }

    // ---- Install -----------------------------------------------------------

    pub fn start_install(
        &mut self,
        owner: AnyWindowHandle,
        cx: &mut Context<Self>,
        overwrite: bool,
    ) {
        if self.blocker().is_some() {
            return;
        }
        let Some(destination) = self.destination.clone() else {
            return;
        };
        let roms: Vec<PathBuf> = self.verified().map(|(r, _)| r.path.clone()).collect();
        if roms.is_empty() || roms.len() > 3 {
            return;
        }
        // One fixed request; immutable for the lifetime of the job.
        let req = BuildRequest {
            roms,
            destination,
            overwrite_generated: overwrite,
            title_image: None,
            dry_run: false,
            field_scale: self.field_scale,
        };
        let cancel = worker::run(
            cx,
            "install",
            move |events, cancel| johjoh_core::build::build(&req, events, cancel),
            |view: &mut Johjoh, msg, cx| view.build_message(msg, cx),
        );
        self.running = Some(Running {
            cancel,
            latest: None,
            cancelling: false,
            owner,
        });
        self.outcome = None;
        self.push_log("Installing…");
        cx.notify();
    }

    /// Explicit overwrite consent is a rare, one-shot sheet shown only when
    /// the core reports differing Johjoh-owned files. No persistent checkbox,
    /// no sheet on a normal install. `plan` repeats verification on retry,
    /// which is acceptable for this rare route.
    fn conflict_alert(&mut self, owner: AnyWindowHandle, cx: &mut Context<Self>) {
        let root = cx.entity();
        let alert = Alert::new("Johjoh is already installed here. Replace Johjoh’s existing files?")
            .message("Only files created by Johjoh will be replaced. Save data and unrelated files are not changed.")
            .button(AlertButton::new("cancel", "Cancel").role(AlertRole::Cancel))
            .button(AlertButton::new("replace", "Replace").role(AlertRole::Default))
            .on_result(move |result, window, cx| {
                if !result.cancelled {
                    let owner = window.window_handle();
                    root.update(cx, |this, cx| this.start_install(owner, cx, true));
                }
            });
        alert.begin_sheet(owner, cx);
    }

    fn build_message(
        &mut self,
        msg: worker::Msg<
            Result<(johjoh_core::build::Plan, Option<BuildReport>), johjoh_core::Error>,
        >,
        cx: &mut Context<Self>,
    ) {
        match msg {
            worker::Msg::Progress(e) => {
                let note = if e.note.is_empty() {
                    None
                } else {
                    Some(e.note.clone())
                };
                let changed = self
                    .running
                    .as_ref()
                    .and_then(|r| r.latest.as_ref())
                    .map(|p| p.stage)
                    != Some(e.stage);
                if changed {
                    self.push_log(note.unwrap_or_else(|| stage_text(e.stage).to_string()));
                }
                if let Some(r) = &mut self.running {
                    r.latest = Some(e);
                }
            }
            worker::Msg::Done(result) => {
                let owner = self.running.as_ref().map(|r| r.owner);
                // `running` is cleared exactly once, on every terminal message.
                self.running = None;
                self.outcome = Some(match result {
                    Ok((_, Some(report))) => {
                        self.push_log(installed_summary(report.game_count()));
                        for o in &report.outputs {
                            self.push_log(format!("{} ({} bytes)", o.path, o.size));
                        }
                        for w in &report.warnings {
                            self.push_log(w.clone());
                        }
                        // Route through set_page so the toolbar's published
                        // checked state follows the visible page (e.g. when
                        // the user was watching Log during the install).
                        self.set_page(Page::Install, cx);
                        Outcome::Built(report)
                    }
                    Ok((_, None)) => Outcome::Failed {
                        kind: ErrorKind::Io,
                        message: "nothing was installed".into(),
                    },
                    Err(e) => {
                        self.push_log(format!("error: {}", e.message));
                        if e.kind == ErrorKind::DestinationConflict {
                            // Consent is requested in a sheet; nothing changed.
                            if let Some(owner) = owner {
                                self.conflict_alert(owner, cx);
                            }
                        }
                        Outcome::Failed {
                            kind: e.kind,
                            message: e.message,
                        }
                    }
                });
            }
            worker::Msg::Lost => {
                self.running = None;
                self.outcome = Some(Outcome::Cancelled);
            }
        }
    }

    pub fn cancel_install(&mut self, cx: &mut Context<Self>) {
        if let Some(r) = &mut self.running {
            r.cancel.cancel();
            r.cancelling = true;
            self.push_log("Cancelling…");
            cx.notify();
        }
    }

    // ---- Status -----------------------------------------------------------

    pub fn status(&self) -> (String, Option<String>) {
        if let Some(running) = &self.running {
            let (text, game) = match &running.latest {
                Some(e) => (stage_text(e.stage), e.game),
                None => (stage_text(Stage::FetchRelease), None),
            };
            let line = match game {
                Some(g) => format!("{}…", game_stage(g, text)),
                None => format!("{text}…"),
            };
            return (line, None);
        }
        match &self.outcome {
            Some(Outcome::Built(report)) => (
                installed_summary(report.game_count()),
                self.destination.as_ref().map(|p| file_name(p)),
            ),
            Some(Outcome::Cancelled) => (
                "Install cancelled".into(),
                Some("Nothing was changed.".into()),
            ),
            Some(Outcome::Failed { kind, .. }) => {
                (advice(*kind).into(), Some("See Log for details.".into()))
            }
            None => match self.blocker() {
                Some("Add a game.") => (
                    "Add a game".into(),
                    Some("Drop a .nds ROM, or choose one.".into()),
                ),
                Some("Choose an SD card.") => (
                    "Choose an SD card".into(),
                    Some("Click the SD card to choose a folder.".into()),
                ),
                Some("Waiting for the ROM check to finish.") => ("Checking the ROM…".into(), None),
                Some("Remove the ROM that failed its check.") => (
                    "A ROM failed its check".into(),
                    Some("Remove it and try another.".into()),
                ),
                _ => ("Ready to install".into(), None),
            },
        }
    }

    pub fn progress(&self, id: &'static str, _cx: &mut App) -> Option<gpui::AnyElement> {
        let f = self
            .running
            .as_ref()
            .and_then(|r| r.latest.as_ref())
            .and_then(fraction);
        Some(
            silvestris::controls::ProgressIndicator::new(id, "Install progress", f)
                .into_any_element(),
        )
    }

    /// Display slots in stable game order so three concurrent checks never
    /// shuffle the rack. Checking/failed rows stay after the verified ones.
    pub fn ordered_roms(&self) -> Vec<&RomRow> {
        order_rows(&self.roms)
    }
}

impl Drop for Johjoh {
    fn drop(&mut self) {
        if let Some(r) = &self.running {
            r.cancel.cancel();
        }
        for r in &self.roms {
            r.cancel.cancel();
        }
    }
}

impl Render for Johjoh {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let body = match self.page {
            Page::Install => crate::views::install::render(self, window, cx).into_any_element(),
            Page::Log => crate::views::log::render(self, window, cx).into_any_element(),
        };
        div()
            .size_full()
            .key_context(crate::CONTEXT)
            .track_focus(&self.focus)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrevious, window, cx| window.focus_prev(cx))
            .text_size(px(theme.type_.size_regular))
            .text_color(hsla(theme.colors.text))
            .child(
                silvestris::chrome::WindowFrame::new("johjoh")
                    .fixed_size()
                    .toolbar(
                        commands::toolbar_surface(self.registry.clone(), window, cx),
                        commands::toolbar(self.registry.clone()).height(cx),
                    )
                    // One body surface, owned here, shared by Install and Log.
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .child(BrushedMetalSurface::body(window, cx))
                            .child(body),
                    ),
            )
    }
}

/// One shared formatter for user-facing completion text and Log entries.
pub fn installed_summary(count: usize) -> String {
    let noun = if count == 1 { "game" } else { "games" };
    format!("Installed {count} {noun}.")
}

pub fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

/// Verified games in rack order, checking/failed rows last. A stable sort
/// keeps those pending rows in the order they were added.
pub fn order_rows(rows: &[RomRow]) -> Vec<&RomRow> {
    let mut ordered: Vec<&RomRow> = rows.iter().collect();
    ordered.sort_by_key(|r| match &r.state {
        RomState::Verified(i) => Game::ALL
            .iter()
            .position(|g| *g == i.game)
            .unwrap_or(Game::ALL.len()),
        _ => Game::ALL.len(),
    });
    ordered
}

/// Pure availability rule behind the one segmented control. The caller feeds
/// it `Inspection.game`/`GameProfile.port`, never a filename.
pub fn scale_availability_for(games: impl Iterator<Item = Game>, busy: bool) -> ScaleAvailability {
    let mut kohjoh = false;
    let mut sinjoh = false;
    for game in games {
        match game.profile().port {
            Port::Kohjoh => kohjoh = true,
            Port::Sinjoh => sinjoh = true,
        }
    }
    let (enabled, presentation, note) = match (kohjoh, sinjoh) {
        (true, true) => (
            true,
            ScalePresentation::Mixed,
            Some("Applies to HeartGold and SoulSilver only."),
        ),
        (true, false) => (true, ScalePresentation::Kohjoh, None),
        (false, true) => (false, ScalePresentation::SinjohOnly, None),
        (false, false) => (false, ScalePresentation::NoGames, None),
    };
    ScaleAvailability {
        enabled: enabled && !busy,
        presentation,
        note,
    }
}

/// The one sentence to the right of the compact selector, owned here so
/// `render()` never duplicates string matching.
pub fn scale_description(choice: FieldScaleChoice) -> &'static str {
    match choice {
        FieldScaleChoice::SharpWide => "Sharp, wider perspective.",
        FieldScaleChoice::Original125 => "Upscaled original perspective.",
        FieldScaleChoice::SharpLarge => "Sharp with bigger sprites.",
    }
}

fn fraction(e: &Event) -> Option<f32> {
    match e.total {
        Some(t) if t > 0 => Some((e.done as f32 / t as f32).clamp(0.0, 1.0)),
        _ => None,
    }
}

fn stage_text(stage: Stage) -> &'static str {
    match stage {
        Stage::FetchRelease => "Downloading the latest release",
        Stage::ParseNitroFs => "Reading game data",
        Stage::WritePak => "Writing game data",
        Stage::VerifyRom => "Checking the ROM",
        Stage::VerifyPak => "Checking game data",
        Stage::ReadBanner => "Reading the ROM icon",
        Stage::ComposeTitle => "Making HOME Menu artwork",
        Stage::WriteSmdh => "Making the HOME Menu icon",
        Stage::AssembleCia => "Building the HOME Menu forwarder",
        Stage::InspectCia => "Checking the forwarder",
        Stage::StageApp => "Staging the app",
        Stage::Commit => "Installing files",
        Stage::Done => "Installed",
    }
}

fn game_stage(game: Game, stage: &'static str) -> String {
    let name = match game {
        Game::HeartGold => "Kohjoh",
        Game::SoulSilver => "Kohjoh",
        Game::Platinum => "Sinjoh",
    };
    if stage == stage_text(Stage::FetchRelease) {
        format!("Downloading {name}")
    } else if stage == stage_text(Stage::WritePak) {
        format!("Writing {} game data", game.profile().display)
    } else {
        stage.to_string()
    }
}

/// Recovery advice per error class. The primary line tells the user what to
/// do; raw detail goes to Log.
fn advice(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::Release => "Couldn’t download the latest release",
        ErrorKind::DestinationConflict => "Johjoh’s files already exist here",
        ErrorKind::ExternalTool => "Couldn’t build the HOME Menu forwarder",
        ErrorKind::Verification => "An installed file did not verify",
        ErrorKind::Art => "Couldn’t make the HOME Menu artwork",
        ErrorKind::MissingBundle => "Johjoh’s bundled tools are missing",
        ErrorKind::Io => "The SD card could not be written",
        ErrorKind::UnsupportedRom | ErrorKind::MalformedRom => "That ROM is not supported",
        ErrorKind::Cancelled => "Install cancelled",
        ErrorKind::InvalidArguments => "Check the selected ROMs and destination",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use johjoh_core::inspect::Inspection;

    fn verified(id: u64, game: Game) -> RomRow {
        let info = Inspection {
            game,
            rom: "test.nds",
            revision: 0,
            sha1: String::new(),
            size: 0,
            header_title: String::new(),
            game_code: None,
            maker_code: String::new(),
            banner_version: None,
            titles: Vec::new(),
            banner_error: None,
            pak_files: 0,
            pak_overlays: 0,
            pak_bytes: 0,
            pak_build_id: "test",
            title_archive_members: None,
            publisher: "test",
            icon: None,
        };
        RomRow {
            id,
            path: PathBuf::from(format!("{id}.nds")),
            state: RomState::Verified(Box::new(info)),
            cancel: Cancel::default(),
        }
    }

    #[test]
    fn the_rack_uses_stable_game_order_not_completion_order() {
        let rows = [
            verified(1, Game::Platinum),
            verified(2, Game::SoulSilver),
            verified(3, Game::HeartGold),
        ];
        let order: Vec<Game> = order_rows(&rows)
            .iter()
            .map(|r| match &r.state {
                RomState::Verified(i) => i.game,
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(order, [Game::HeartGold, Game::SoulSilver, Game::Platinum]);
    }

    #[test]
    fn scaling_availability_follows_the_port_not_the_filename() {
        let none = scale_availability_for(std::iter::empty(), false);
        assert!(!none.enabled);
        assert_eq!(none.presentation, ScalePresentation::NoGames);
        assert_eq!(none.note, None);

        let platinum = scale_availability_for(std::iter::once(Game::Platinum), false);
        assert!(!platinum.enabled);
        assert_eq!(platinum.presentation, ScalePresentation::SinjohOnly);
        assert_eq!(platinum.note, None);
        let obsolete = ["Sinjoh scaling ", "isn't available yet."].concat();
        assert!(!platinum.note.is_some_and(|n| n.contains(&obsolete)));

        for game in [Game::HeartGold, Game::SoulSilver] {
            let kohjoh = scale_availability_for(std::iter::once(game), false);
            assert!(kohjoh.enabled);
            assert_eq!(kohjoh.presentation, ScalePresentation::Kohjoh);
            assert_eq!(kohjoh.note, None, "HG/SS need no redundant second line");
        }
        let both = scale_availability_for([Game::HeartGold, Game::SoulSilver].into_iter(), false);
        assert_eq!(both.presentation, ScalePresentation::Kohjoh);
        let mixed = scale_availability_for([Game::HeartGold, Game::Platinum].into_iter(), false);
        assert!(mixed.enabled);
        assert_eq!(mixed.presentation, ScalePresentation::Mixed);
        assert_eq!(
            mixed.note,
            Some("Applies to HeartGold and SoulSilver only.")
        );
        let all = scale_availability_for(Game::ALL.into_iter(), false);
        assert_eq!(all.presentation, ScalePresentation::Mixed);
        let busy = scale_availability_for(std::iter::once(Game::HeartGold), true);
        assert!(!busy.enabled, "an active install must disable the control");
        assert_eq!(busy.presentation, ScalePresentation::Kohjoh);

        assert_eq!(
            scale_description(FieldScaleChoice::SharpWide),
            "Sharp, wider perspective."
        );
        assert_eq!(
            scale_description(FieldScaleChoice::Original125),
            "Upscaled original perspective."
        );
        assert_eq!(
            scale_description(FieldScaleChoice::SharpLarge),
            "Sharp with bigger sprites."
        );
    }

    #[test]
    fn installed_counts_use_one_grammatical_formatter() {
        assert_eq!(installed_summary(1), "Installed 1 game.");
        assert_eq!(installed_summary(2), "Installed 2 games.");
        assert_eq!(installed_summary(3), "Installed 3 games.");
    }
}
