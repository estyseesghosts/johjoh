//! johjoh desktop app: one window, Silvestris Aqua Light only.
//!
//! The UI owns display state; johjoh-core owns validation and every
//! filesystem change. All ROM hashing and packaging runs on worker threads
//! (see `worker`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod worker;

use std::path::{Path, PathBuf};

use gpui::{
    div, prelude::*, px, size, App, Bounds, Context, ExternalPaths, FocusHandle, FontWeight,
    PathPromptOptions, SharedString, Window,
};
use johjoh_core::build::BuildReport;
use johjoh_core::inspect::Inspection;
use johjoh_core::{
    ArtMode, BuildRequest, Cancel, ErrorKind, Event, Game, Layout, PackageKind, Stage,
};
use silvestris::chrome::{fixed_window_options, open_window, WindowFrame};
use silvestris::controls::{
    notice, Button, ButtonStyle, CheckState, Checkbox, ControlSize, Disclosure, ProgressIndicator,
    RadioGroup, RadioOption,
};
use silvestris::convert::hsla;
use silvestris::{ActiveTheme, ThemeId, ThemePreference};

use worker::Msg;

gpui::actions!(johjoh, [FocusNext, FocusPrevious]);

const CONTEXT: &str = "Johjoh";

enum RomState {
    Checking(Option<f32>),
    Verified(Box<Inspection>),
    Failed(String),
}

struct RomRow {
    id: u64,
    path: PathBuf,
    state: RomState,
    cancel: Cancel,
}

struct Running {
    cancel: Cancel,
    latest: Option<Event>,
    cancelling: bool,
}

enum Outcome {
    Built(BuildReport),
    Failed { kind: ErrorKind, message: String },
}

struct Johjoh {
    focus: FocusHandle,
    roms: Vec<RomRow>,
    next_id: u64,
    art: ArtMode,
    kind: PackageKind,
    generic_games: Vec<Game>,
    destination: Option<PathBuf>,
    overwrite: bool,
    latest_release: bool,
    running: Option<Running>,
    outcome: Option<Outcome>,
    show_details: bool,
}

impl Johjoh {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Johjoh {
            focus,
            roms: Vec::new(),
            next_id: 0,
            art: ArtMode::Original,
            kind: PackageKind::Full,
            generic_games: Vec::new(),
            destination: None,
            overwrite: false,
            latest_release: false,
            running: None,
            outcome: None,
            show_details: false,
        }
    }

    fn busy(&self) -> bool {
        self.running.is_some()
    }

    // ---- ROMs -------------------------------------------------------------

    fn add_roms(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        for path in paths {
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
            self.roms.push(RomRow {
                id,
                path,
                state: RomState::Checking(None),
                cancel,
            });
        }
        self.outcome = None;
        cx.notify();
    }

    fn rom_message(&mut self, id: u64, msg: Msg<Result<Inspection, johjoh_core::Error>>) {
        let Some(pos) = self.roms.iter().position(|r| r.id == id) else {
            return;
        };
        match msg {
            Msg::Progress(e) => {
                self.roms[pos].state = RomState::Checking(fraction(&e));
            }
            Msg::Done(Ok(info)) => {
                // One ROM per game: a newer ROM for the same game replaces the
                // older row rather than building the game twice.
                let game = info.game;
                self.roms[pos].state = RomState::Verified(Box::new(info));
                self.roms.retain(|r| {
                    r.id == id || !matches!(&r.state, RomState::Verified(i) if i.game == game)
                });
            }
            Msg::Done(Err(e)) => self.roms[pos].state = RomState::Failed(e.message),
            Msg::Lost => {
                self.roms[pos].state = RomState::Failed("the ROM check stopped unexpectedly".into())
            }
        }
    }

    fn remove_rom(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(r) = self.roms.iter().find(|r| r.id == id) {
            r.cancel.cancel();
        }
        self.roms.retain(|r| r.id != id);
        cx.notify();
    }

    fn browse_roms(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add ROMs".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update(cx, |view, cx| view.add_roms(paths, cx));
            }
        })
        .detach();
    }

    fn browse_destination(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = rx.await {
                if let Some(p) = paths.pop() {
                    let _ = this.update(cx, |view, cx| {
                        view.destination = Some(p);
                        view.outcome = None;
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    // ---- Build ------------------------------------------------------------

    fn verified(&self) -> impl Iterator<Item = (&RomRow, &Inspection)> {
        self.roms.iter().filter_map(|r| match &r.state {
            RomState::Verified(i) => Some((r, i.as_ref())),
            _ => None,
        })
    }

    fn generic_only(&self) -> bool {
        self.roms.is_empty() && self.kind == PackageKind::Cia && self.art == ArtMode::Programmer
    }

    /// Why Build is disabled, or None when it can run.
    fn blocker(&self) -> Option<&'static str> {
        if self.busy() {
            return Some("A build is running.");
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
            .any(|r| matches!(r.state, RomState::Failed(_)))
        {
            return Some("Remove the ROM that failed its check.");
        }
        if self.generic_only() {
            if self.generic_games.is_empty() {
                return Some("Choose which games to make a forwarder CIA for.");
            }
        } else if self.verified().next().is_none() {
            return Some("Add a ROM.");
        }
        if self.destination.is_none() {
            return Some("Choose a destination folder.");
        }
        None
    }

    fn start_build(&mut self, cx: &mut Context<Self>) {
        if self.blocker().is_some() {
            return;
        }
        let Some(destination) = self.destination.clone() else {
            return;
        };
        // The request is immutable once the job starts (docs/10).
        let req = BuildRequest {
            roms: if self.generic_only() {
                Vec::new()
            } else {
                self.verified().map(|(r, _)| r.path.clone()).collect()
            },
            games_without_rom: if self.generic_only() {
                self.generic_games.clone()
            } else {
                Vec::new()
            },
            art: self.art,
            kind: self.kind,
            layout: Layout::SdRoot,
            destination,
            overwrite_generated: self.overwrite,
            title_image: None,
            port_release: if self.latest_release {
                johjoh_core::ReleasePolicy::Latest {
                    refresh: false,
                    offline: false,
                }
            } else {
                johjoh_core::ReleasePolicy::Bundled
            },
            app_3dsx_overrides: Default::default(),
            dry_run: false,
        };
        let cancel = worker::run(
            cx,
            "build",
            move |events, cancel| johjoh_core::build::build(&req, events, cancel),
            |view: &mut Johjoh, msg, _| view.build_message(msg),
        );
        self.running = Some(Running {
            cancel,
            latest: None,
            cancelling: false,
        });
        self.outcome = None;
        self.show_details = false;
        cx.notify();
    }

    fn build_message(
        &mut self,
        msg: Msg<Result<(johjoh_core::build::Plan, Option<BuildReport>), johjoh_core::Error>>,
    ) {
        match msg {
            Msg::Progress(e) => {
                if let Some(r) = &mut self.running {
                    r.latest = Some(e);
                }
            }
            Msg::Done(result) => {
                self.running = None;
                self.outcome = Some(match result {
                    Ok((_, Some(report))) => Outcome::Built(report),
                    Ok((_, None)) => Outcome::Failed {
                        kind: ErrorKind::Io,
                        message: "nothing was built".into(),
                    },
                    Err(e) => Outcome::Failed {
                        kind: e.kind,
                        message: e.message,
                    },
                });
            }
            Msg::Lost => {
                self.running = None;
                self.outcome = Some(Outcome::Failed {
                    kind: ErrorKind::Io,
                    message: "the build stopped unexpectedly; no files were moved into place"
                        .into(),
                });
            }
        }
    }

    fn cancel_build(&mut self, cx: &mut Context<Self>) {
        if let Some(r) = &mut self.running {
            r.cancel.cancel();
            r.cancelling = true;
            cx.notify();
        }
    }
}

impl Drop for Johjoh {
    fn drop(&mut self) {
        // Closing the window stops work; core rolls back and kills tools.
        if let Some(r) = &self.running {
            r.cancel.cancel();
        }
        for r in &self.roms {
            r.cancel.cancel();
        }
    }
}

// ---- Text -------------------------------------------------------------------

fn fraction(e: &Event) -> Option<f32> {
    match e.total {
        Some(t) if t > 0 => Some((e.done as f32 / t as f32).clamp(0.0, 1.0)),
        _ => None,
    }
}

fn stage_text(stage: Stage) -> &'static str {
    match stage {
        Stage::VerifyRom => "Checking the ROM",
        Stage::ParseNitroFs => "Reading the game's files",
        Stage::WritePak => "Writing game data",
        Stage::VerifyPak => "Checking game data",
        Stage::ReadBanner => "Reading the DS icon and titles",
        Stage::ComposeTitle => "Building the title scene",
        Stage::WriteSmdh => "Making the HOME Menu icon",
        Stage::AssembleCia => "Building the forwarder CIA",
        Stage::InspectCia => "Checking the forwarder CIA",
        Stage::StageApp => "Copying the app",
        Stage::FetchRelease => "Getting the latest release",
        Stage::Commit => "Moving files into place",
        Stage::Done => "Done",
    }
}

/// Recovery advice per error class (docs/10 "each has distinct recovery
/// advice").
fn advice(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::InvalidArguments => "Check the selected options and try again.",
        ErrorKind::UnsupportedRom => {
            "johjoh only accepts clean dumps of Pokémon HeartGold (USA), SoulSilver (USA) and Platinum (USA). Patched, trimmed or other-region ROMs are not supported."
        }
        ErrorKind::MalformedRom => "The ROM file looks damaged. Dump the cartridge again.",
        ErrorKind::MissingBundle => "johjoh's bundled tools are missing or changed. Reinstall johjoh.",
        ErrorKind::Art => "The HOME Menu art could not be made. Programmer art does not need the ROM's title scene.",
        ErrorKind::ExternalTool => "A packaging tool failed. Nothing was moved into the destination.",
        ErrorKind::DestinationConflict => {
            "Tick “Replace files johjoh made earlier” to replace them. Saves and other files are never touched."
        }
        ErrorKind::Verification => "An output did not match what was written. Check the destination drive and try again.",
        ErrorKind::Cancelled => "Nothing was changed in the destination.",
        ErrorKind::Release => {
            "The latest Kohjoh/Sinjoh release could not be downloaded or verified. Check your connection (GitHub limits anonymous requests per hour), or untick the latest-release option to use the copy johjoh ships with."
        }
        ErrorKind::Io => "Check that the destination has free space and that you can write to it.",
    }
}

fn display_path(p: &Path) -> String {
    let s = p.display().to_string();
    s.strip_prefix(r"\\?\").map(str::to_owned).unwrap_or(s)
}

fn kind_index(k: PackageKind) -> usize {
    match k {
        PackageKind::Full => 0,
        PackageKind::Cia => 1,
        PackageKind::Data => 2,
    }
}

const KINDS: [PackageKind; 3] = [PackageKind::Full, PackageKind::Cia, PackageKind::Data];

// ---- Rendering --------------------------------------------------------------

fn heading(text: &'static str, cx: &App) -> impl IntoElement {
    let t = cx.theme();
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hsla(t.colors.text))
        .child(text)
}

fn caption(text: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    let t = cx.theme();
    div()
        .text_size(px(t.type_.size_small))
        .text_color(hsla(t.colors.text_secondary))
        .child(text.into())
}

fn group(cx: &App) -> gpui::Div {
    let t = cx.theme();
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .p(px(10.))
        .rounded(px(4.))
        .border_1()
        .border_color(hsla(t.colors.group_border))
        .bg(hsla(t.colors.group_fill))
}

impl Johjoh {
    fn render_roms(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let busy = self.busy();
        let mut rows = div().flex().flex_col().gap(px(4.));
        for row in &self.roms {
            let id = row.id;
            let (title, status, ink) = match &row.state {
                RomState::Checking(f) => (
                    row.path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    match f {
                        Some(f) => format!("Checking… {:.0}%", f * 100.0),
                        None => "Checking…".into(),
                    },
                    theme.colors.text_secondary,
                ),
                RomState::Verified(i) => (
                    i.rom.to_string(),
                    format!("verified · SHA-1 {}…", &i.sha1[..8]),
                    theme.colors.success,
                ),
                RomState::Failed(m) => (
                    row.path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    m.clone(),
                    theme.colors.error,
                ),
            };
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().truncate().child(title))
                            .child(
                                div()
                                    .text_size(px(theme.type_.size_small))
                                    .text_color(hsla(ink))
                                    .child(status),
                            ),
                    )
                    .child(
                        Button::new(("remove-rom", id as usize), "Remove")
                            .size(ControlSize::Small)
                            .disabled(busy)
                            .on_click(cx.listener(move |view, _, _, cx| view.remove_rom(id, cx))),
                    ),
            );
        }
        let drop_zone = div()
            .id("rom-drop")
            .flex()
            .items_center()
            .gap(px(10.))
            .p(px(10.))
            .rounded(px(4.))
            .border_1()
            .border_dashed()
            .border_color(hsla(theme.colors.separator))
            .bg(hsla(theme.colors.content))
            .drag_over::<ExternalPaths>(move |style, _, _, _| {
                style.border_color(hsla(theme.colors.focus_ring))
            })
            .on_drop(cx.listener(|view, paths: &ExternalPaths, _, cx| {
                view.add_roms(paths.paths().to_vec(), cx);
            }))
            .child(
                div()
                    .flex_1()
                    .child(caption("Drop .nds files here, or", cx)),
            )
            .child(
                Button::new("browse-roms", "Choose ROMs…")
                    .disabled(busy)
                    .on_click(cx.listener(|view, _, _, cx| view.browse_roms(cx))),
            );
        group(cx)
            .child(heading("Game ROMs", cx))
            .child(caption(
                "HeartGold, SoulSilver or Platinum (USA). Your ROM is only read, never changed.",
                cx,
            ))
            .when(!self.roms.is_empty(), |g| g.child(rows))
            .child(drop_zone)
    }

    fn render_options(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.busy();
        let art = RadioGroup::new(
            "art",
            "HOME Menu appearance",
            vec![
                RadioOption::new("Original icon, titles and title-screen art from your ROM"),
                RadioOption::new("Kohjoh / Sinjoh programmer art"),
            ],
        )
        .selected(Some(match self.art {
            ArtMode::Original => 0,
            ArtMode::Programmer => 1,
        }))
        .on_select(cx.listener(move |view, i: &usize, _, cx| {
            if !view.busy() {
                view.art = if *i == 0 {
                    ArtMode::Original
                } else {
                    ArtMode::Programmer
                };
                cx.notify();
            }
        }));
        let kind = RadioGroup::new(
            "kind",
            "Packaging",
            vec![
                RadioOption::new("Complete SD card files + forwarder CIA"),
                RadioOption::new("Forwarder CIA only"),
                RadioOption::new("Game data only"),
            ],
        )
        .selected(Some(kind_index(self.kind)))
        .on_select(cx.listener(move |view, i: &usize, _, cx| {
            if !view.busy() {
                view.kind = KINDS[*i];
                cx.notify();
            }
        }));

        let mut generic = div().flex().flex_col().gap(px(4.));
        if self.generic_only() {
            generic = generic.child(caption(
                "No ROM needed for a programmer-art CIA. Make one for:",
                cx,
            ));
            for g in Game::ALL {
                let on = self.generic_games.contains(&g);
                generic = generic.child(
                    Checkbox::new(("generic", g as usize), g.profile().display)
                        .checked(on)
                        .disabled(busy)
                        .on_change(cx.listener(move |view, s: &CheckState, _, cx| {
                            view.generic_games.retain(|x| *x != g);
                            if *s == CheckState::On {
                                view.generic_games.push(g);
                            }
                            cx.notify();
                        })),
                );
            }
        }

        group(cx)
            .flex_1()
            .child(heading("HOME Menu appearance", cx))
            .child(art)
            .child(caption(
                "Original art is rendered from your ROM: the game's own title screen, with its logo and legendary.",
                cx,
            ))
            .child(div().h(px(6.)))
            .child(heading("Packaging", cx))
            .child(kind)
            .child(generic)
            .child(caption(
                "The CIA is a HOME Menu forwarder: it needs the matching .3dsx and game data on the SD card.",
                cx,
            ))
    }

    fn render_destination(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.busy();
        let path = match &self.destination {
            Some(p) => display_path(p),
            None => "No folder chosen".into(),
        };
        group(cx)
            .child(heading("Destination", cx))
            .child(caption("Your SD card's root, or a folder to copy onto it later.", cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().truncate().child(path))
                    .child(
                        Button::new("browse-dest", "Choose…")
                            .disabled(busy)
                            .on_click(cx.listener(|view, _, _, cx| view.browse_destination(cx))),
                    ),
            )
            .child(
                Checkbox::new("overwrite", "Replace files johjoh made earlier")
                    .checked(self.overwrite)
                    .disabled(busy)
                    .on_change(cx.listener(|view, s: &CheckState, _, cx| {
                        view.overwrite = *s == CheckState::On;
                        cx.notify();
                    })),
            )
            .child(
                Checkbox::new("latest-release", "Download the latest Kohjoh/Sinjoh release")
                    .checked(self.latest_release)
                    .disabled(busy)
                    .on_change(cx.listener(|view, s: &CheckState, _, cx| {
                        view.latest_release = *s == CheckState::On;
                        cx.notify();
                    })),
            )
            .child(caption(
                "Off: use the app johjoh ships with. On: fetch the newest stable release from GitHub, verified and cached for next time.",
                cx,
            ))
    }

    fn render_outcome(&mut self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let theme = cx.theme().clone();
        let outcome = self.outcome.as_ref()?;
        Some(match outcome {
            Outcome::Built(report) => {
                let mut list = div()
                    .flex()
                    .flex_col()
                    .text_size(px(theme.type_.size_small))
                    .font_family(theme.type_.mono);
                for o in &report.outputs {
                    list = list.child(o.path.clone());
                }
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(hsla(theme.colors.success)).child("Package built and verified"))
                    .child(list)
                    .children(report.warnings.iter().map(|w| caption(w.clone(), cx)))
                    .child(caption(
                        "Install the CIA with FBI on a 3DS running Luma3DS. Don't share files made from your ROM.",
                        cx,
                    ))
                    .into_any_element()
            }
            Outcome::Failed { kind, message } => {
                let kind = *kind;
                let message = message.clone();
                let headline = if kind == ErrorKind::Cancelled {
                    "Build cancelled"
                } else {
                    "The build failed"
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(notice::error_banner(
                        headline,
                        Button::new("dismiss", "Dismiss")
                            .size(ControlSize::Small)
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.outcome = None;
                                cx.notify();
                            })),
                        cx,
                    ))
                    .child(div().px(px(12.)).child(caption(advice(kind), cx)))
                    .child(
                        div().px(px(12.)).child(
                            Disclosure::new("details", "Details")
                                .expanded(self.show_details)
                                .on_toggle(cx.listener(|view, open: &bool, _, cx| {
                                    view.show_details = *open;
                                    cx.notify();
                                })),
                        ),
                    )
                    .when(self.show_details, |d| {
                        d.child(
                            div()
                                .px(px(12.))
                                .text_size(px(theme.type_.size_small))
                                .font_family(theme.type_.mono)
                                .child(format!("{kind:?}: {message}")),
                        )
                    })
                    .into_any_element()
            }
        })
    }

    /// The build log tile: what the last build made (or why it failed), a
    /// note while one runs, and a hint before the first.
    fn render_log(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.render_outcome(cx) {
            Some(outcome) if !self.busy() => outcome,
            _ => caption(
                if self.busy() {
                    "Building… progress is shown below."
                } else {
                    "Nothing built yet. Add your ROMs, choose a destination, then Build Package."
                },
                cx,
            )
            .into_any_element(),
        };
        group(cx)
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(heading("Build log", cx))
            .child(body)
    }

    fn render_bottom(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (label, progress): (SharedString, Option<gpui::AnyElement>) = match &self.running {
            Some(r) => {
                let text = if r.cancelling {
                    "Cancelling…".to_string()
                } else {
                    match &r.latest {
                        Some(e) => match e.game {
                            Some(g) => format!("{}: {}", g.profile().display, stage_text(e.stage)),
                            None => stage_text(e.stage).to_string(),
                        },
                        None => "Starting…".into(),
                    }
                };
                let f = r.latest.as_ref().and_then(fraction);
                (
                    text.into(),
                    Some(
                        ProgressIndicator::new("build-progress", "Build progress", f)
                            .into_any_element(),
                    ),
                )
            }
            None => (self.blocker().unwrap_or("Ready.").into(), None),
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .w_full()
            .min_w_0()
            .children(progress.map(|p| div().w(px(140.)).flex_none().child(p)))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(theme.type_.size_small))
                    .text_color(hsla(theme.colors.text_secondary))
                    .child(label),
            )
    }

    /// Build / Cancel, in the content area below the option groups.
    fn render_action(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let action = if self.busy() {
            Button::new("cancel", "Cancel")
                .disabled(self.running.as_ref().is_some_and(|r| r.cancelling))
                .on_click(cx.listener(|view, _, _, cx| view.cancel_build(cx)))
        } else {
            Button::new("build", "Build Package")
                .default_button(true)
                .disabled(self.blocker().is_some())
                .on_click(cx.listener(|view, _, _, cx| view.start_build(cx)))
        };
        // After a build: its folder, beside Build in the lower right corner.
        let open = match (&self.outcome, self.busy()) {
            (Some(Outcome::Built(report)), false) => {
                let dest = report.destination.clone();
                Some(
                    Button::new("open-dest", "Open Folder")
                        .on_click(move |_, _, cx| cx.open_with_system(&dest)),
                )
            }
            _ => None,
        };
        div()
            .flex()
            .justify_end()
            .gap(px(8.))
            .children(open)
            .child(action.style(ButtonStyle::Push).min_width(120.))
    }
}

impl Render for Johjoh {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let roms = self.render_roms(cx).into_any_element();
        let options = self.render_options(cx).into_any_element();
        let destination = self.render_destination(cx).into_any_element();
        let action = self.render_action(cx).into_any_element();
        let log = self.render_log(cx).into_any_element();
        let bottom = self.render_bottom(cx).into_any_element();
        let theme = cx.theme().clone();
        div()
            .size_full()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrevious, window, cx| window.focus_prev(cx))
            .text_size(px(theme.type_.size_regular))
            .text_color(hsla(theme.colors.text))
            .child(
                WindowFrame::new("johjoh")
                    .fixed_size()
                    .bottom_bar(bottom)
                    .child(
                        // One fixed window size, so nothing scrolls: a grid of
                        // tiles, what goes in on the left, where it goes and
                        // the build log on the right, both columns ending on
                        // one line; Build below, in the lower right corner.
                        // Sized for three ROMs and a full three-game report.
                        div()
                            .id("content")
                            .size_full()
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .p(px(16.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .flex()
                                    .gap(px(12.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(12.))
                                            .child(roms)
                                            .child(div().flex_1().flex().flex_col().child(options)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(12.))
                                            .child(destination)
                                            .child(log),
                                    ),
                            )
                            .child(action),
                    ),
            )
    }
}

/// The window's one size, in logical pixels.
const WINDOW_W: f32 = 920.;
const WINDOW_H: f32 = 740.;

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        // Aqua Light only: no Geist, no dark mode, no theme switcher.
        if let Err(error) = silvestris::init(ThemePreference::explicit(ThemeId::AQUA_LIGHT), cx) {
            eprintln!("{error:#}");
            cx.quit();
            return;
        }
        cx.bind_keys([
            gpui::KeyBinding::new("tab", FocusNext, Some(CONTEXT)),
            gpui::KeyBinding::new("shift-tab", FocusPrevious, Some(CONTEXT)),
        ]);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(WINDOW_W), px(WINDOW_H)), cx);
        // Fixed size: no resize edges, zoom disabled.
        let options = fixed_window_options("johjoh", bounds, cx);
        if let Err(error) = open_window(options, cx, |window, cx| {
            cx.new(|cx| Johjoh::new(window, cx))
        }) {
            eprintln!("cannot open the window: {error:#}");
            cx.quit();
            return;
        }
        cx.activate(true);
    });
}
