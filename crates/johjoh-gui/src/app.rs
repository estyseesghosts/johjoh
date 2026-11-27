//! `Johjoh` state and actions. All validation and filesystem work lives in
//! `johjoh-core`; this module only owns display state and dispatches jobs.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{div, prelude::*, px, AnyWindowHandle, App, Context, Entity, FocusHandle, Image, Render, Window};
use johjoh_core::build::BuildReport;
use johjoh_core::inspect::Inspection;
use johjoh_core::{BuildRequest, Cancel, ErrorKind, Event, FieldScaleChoice, Game, Stage};
use silvestris::command::CommandRegistry;
use silvestris::core::command::CommandDescriptor;
use silvestris::controls::{Alert, AlertButton, AlertRole};
use silvestris::file_panel::{FileProvider, OpenPanel, SavePanel, StdFsProvider};
use silvestris::convert::hsla;
use silvestris::ActiveTheme;

use johjoh_profiles::Port;

use crate::artwork::Lamp;
use crate::{commands, image, worker, FocusNext, FocusPrevious};

const MAX_LOG: usize = 1000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page {
    Install,
    Log,
}

pub enum RomState {
    Checking(Option<f32>),
    Verified(Box<Inspection>),
    Failed(String),
}

pub struct RomRow {
    pub id: u64,
    pub path: PathBuf,
    pub state: RomState,
    pub cancel: Cancel,
    /// 64x64 nearest-neighbour copy of the verified ROM icon, in memory only.
    pub icon: Option<Arc<Image>>,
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
    /// The one ordinary user option; captured when Install is pressed.
    pub field_scale: FieldScaleChoice,
}

/// Availability and the single explanatory line under the segmented control.
pub struct ScaleAvailability {
    pub enabled: bool,
    pub note: &'static str,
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
            let _ = registry.register(install, move |_, _, cx| {
                r.update(cx, |this, cx| this.set_page(Page::Install, cx));
            }, cx);
            let r = root.clone();
            let _ = registry.register(log, move |_, _, cx| {
                r.update(cx, |this, cx| this.set_page(Page::Log, cx));
            }, cx);
        });
        self.publish_commands(cx);
    }

    fn publish_commands(&self, cx: &mut Context<Self>) {
        let install = self.page == Page::Install;
        let log = self.page == Page::Log;
        self.registry.update(cx, |registry, cx| {
            let _ = registry.publish(CommandDescriptor::radio(commands::VIEW_INSTALL, "Install", "view", install), cx);
            let _ = registry.publish(CommandDescriptor::radio(commands::VIEW_LOG, "Log", "view", log), cx);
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
        let mut kohjoh = false;
        let mut sinjoh = false;
        for (_, info) in self.verified() {
            match info.game.profile().port {
                Port::Kohjoh => kohjoh = true,
                Port::Sinjoh => sinjoh = true,
            }
        }
        let (enabled, note) = match (kohjoh, sinjoh) {
            (true, true) => (true, "Applies to HeartGold and SoulSilver. Sinjoh doesn't support scaling yet."),
            (true, false) => (true, "Applies to HeartGold and SoulSilver."),
            (false, true) => (false, "Display scaling isn't available in Sinjoh yet."),
            (false, false) => (false, "Available for Kohjoh games."),
        };
        ScaleAvailability { enabled: enabled && !self.busy(), note }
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
        if self.roms.iter().any(|r| matches!(r.state, RomState::Checking(_))) {
            return Some("Waiting for the ROM check to finish.");
        }
        if self.roms.iter().any(|r| matches!(r.state, RomState::Failed(_))) {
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

    /// The single path for both OpenPanel selection and external drops.
    pub fn add_roms(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        for path in paths {
            if path.is_dir() || !path.to_string_lossy().to_ascii_lowercase().ends_with(".nds") {
                continue;
            }
            if self.roms.iter().any(|r| r.path == path) {
                continue;
            }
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
            self.roms.push(RomRow { id, path, state: RomState::Checking(None), cancel, icon: None });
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
                // NN-scale 32x32 to exactly 64x64; keep it in process memory.
                let icon = info.icon.as_ref().and_then(|i| image::to_gpu_image(&i.resize_nearest(64, 64)));
                let game = info.game;
                let label = format!("{} · {} verified", file_name(&self.roms[pos].path), game);
                self.push_log(label);
                self.roms[pos].icon = icon;
                self.roms[pos].state = RomState::Verified(Box::new(info));
                // A newly verified ROM replaces the older row for the same game.
                self.roms.retain(|r| r.id == id || !matches!(&r.state, RomState::Verified(i) if i.game == game));
            }
            worker::Msg::Done(Err(e)) => {
                self.push_log(format!("{}: {}", file_name(&self.roms[pos].path), e.message));
                self.roms[pos].state = RomState::Failed(e.message);
            }
            worker::Msg::Lost => self.roms[pos].state = RomState::Failed("the ROM check stopped unexpectedly".into()),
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
        cx.notify();
    }

    pub fn set_destination(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        self.destination = Some(path.clone());
        // Keep verified ROMs; clear stale outcomes only.
        self.outcome = None;
        self.push_log(format!("Destination: {}", file_name(&path)));
        cx.notify();
    }

    pub fn browse_roms(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = cx.entity();
        let provider: Rc<dyn FileProvider> = Rc::new(StdFsProvider::new());
        OpenPanel::new(provider)
            .title("Choose Game ROMs")
            .can_choose_files(true)
            .can_choose_directories(false)
            .allows_multiple(true)
            .allowed_types(["nds"])
            .on_finish(move |outcome, cx| {
                if outcome.accepted() {
                    let paths = outcome.paths.clone();
                    root.update(cx, |this, cx| this.add_roms(paths, cx));
                }
            })
            .begin_sheet(window.window_handle(), window, cx);
    }

    pub fn browse_destination(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = cx.entity();
        let provider: Rc<dyn FileProvider> = Rc::new(StdFsProvider::new());
        OpenPanel::new(provider)
            .title("Choose SD Card")
            .can_choose_files(false)
            .can_choose_directories(true)
            .allows_multiple(false)
            .on_finish(move |outcome, cx| {
                if let Some(path) = outcome.first_path().cloned() {
                    root.update(cx, |this, cx| this.set_destination(path, cx));
                }
            })
            .begin_sheet(window.window_handle(), window, cx);
    }

    pub fn save_log(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = cx.entity();
        let provider: Rc<dyn FileProvider> = Rc::new(StdFsProvider::new());
        SavePanel::new(provider)
            .name("johjoh-log.txt")
            .allowed_types(["txt"])
            .on_finish(move |outcome, _cx| {
                if let Some(path) = outcome.first_path() {
                    let text = root.read(_cx).log.iter().map(String::as_str).collect::<Vec<_>>().join("\n");
                    let _ = std::fs::write(path, text + "\n");
                }
            })
            .begin_sheet(window.window_handle(), window, cx);
    }

    // ---- Install -----------------------------------------------------------

    pub fn start_install(&mut self, owner: AnyWindowHandle, cx: &mut Context<Self>, overwrite: bool) {
        if self.blocker().is_some() {
            return;
        }
        let Some(destination) = self.destination.clone() else { return };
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
        self.running = Some(Running { cancel, latest: None, cancelling: false, owner });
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
        msg: worker::Msg<Result<(johjoh_core::build::Plan, Option<BuildReport>), johjoh_core::Error>>,
        cx: &mut Context<Self>,
    ) {
        match msg {
            worker::Msg::Progress(e) => {
                let note = if e.note.is_empty() { None } else { Some(e.note.clone()) };
                let changed = self.running.as_ref().and_then(|r| r.latest.as_ref()).map(|p| p.stage) != Some(e.stage);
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
                        self.push_log(format!("Installed {} games.", report.game_count()));
                        for o in &report.outputs {
                            self.push_log(format!("{} ({} bytes)", o.path, o.size));
                        }
                        for w in &report.warnings {
                            self.push_log(w.clone());
                        }
                        self.page = Page::Install;
                        Outcome::Built(report)
                    }
                    Ok((_, None)) => Outcome::Failed { kind: ErrorKind::Io, message: "nothing was installed".into() },
                    Err(e) => {
                        self.push_log(format!("error: {}", e.message));
                        if e.kind == ErrorKind::DestinationConflict {
                            // Consent is requested in a sheet; nothing changed.
                            if let Some(owner) = owner {
                                self.conflict_alert(owner, cx);
                            }
                        }
                        Outcome::Failed { kind: e.kind, message: e.message }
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

    pub fn status(&self) -> (String, Option<String>, Lamp) {
        if let Some(running) = &self.running {
            let (text, game) = match &running.latest {
                Some(e) => (stage_text(e.stage), e.game),
                None => (stage_text(Stage::FetchRelease), None),
            };
            let line = match game {
                Some(g) => format!("{}…", game_stage(g, text)),
                None => format!("{text}…"),
            };
            return (line, None, Lamp::Amber);
        }
        match &self.outcome {
            Some(Outcome::Built(report)) => (
                format!("Installed {} games.", report.game_count()),
                self.destination.as_ref().map(|p| file_name(p)),
                Lamp::Green,
            ),
            Some(Outcome::Cancelled) => ("Install cancelled".into(), Some("Nothing was changed.".into()), Lamp::Neutral),
            Some(Outcome::Failed { kind, .. }) => (advice(*kind).into(), Some("See Log for details.".into()), Lamp::Red),
            None => {
                let blocker = self.blocker();
                match blocker {
                    Some("Add a game.") => ("Add a game".into(), Some("Drop a .nds ROM, or choose one.".into()), Lamp::Neutral),
                    Some("Choose an SD card.") => ("Choose an SD card".into(), Some("Click the SD card to choose a folder.".into()), Lamp::Neutral),
                    Some("Waiting for the ROM check to finish.") => ("Checking…".into(), None, Lamp::Amber),
                    Some("Remove the ROM that failed its check.") => ("A ROM failed its check".into(), Some("Remove it and try another.".into()), Lamp::Red),
                    _ => ("Ready to install".into(), None, Lamp::Green),
                }
            }
        }
    }

    pub fn progress(&self, _cx: &mut App) -> Option<gpui::AnyElement> {
        let f = self.running.as_ref().and_then(|r| r.latest.as_ref()).and_then(fraction);
        Some(silvestris::controls::ProgressIndicator::new("install-progress", "Install progress", f).into_any_element())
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
                    .toolbar_component(commands::toolbar(self.registry.clone()), cx)
                    .child(body),
            )
    }
}

pub fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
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
        format!("Downloading the latest {name} release")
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
