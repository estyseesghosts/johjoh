//! Johjoh desktop app: one fixed Aqua-Light utility window.
//!
//! Initialization and window creation live here. State and actions are in
//! `app`, toolbar commands in `commands`, the two pages in `views`, app-owned
//! drawings in `artwork`, ROM-icon conversion in `image`, and off-thread jobs
//! in `worker`. johjoh-core owns validation and every filesystem change.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod artwork;
mod commands;
mod image;
mod views;
mod worker;

use gpui::{px, size, App, AppContext, Bounds};
use silvestris::{ThemeId, ThemePreference};

use crate::app::Johjoh;

gpui::actions!(johjoh, [FocusNext, FocusPrevious]);

const CONTEXT: &str = "Johjoh";
/// Fixed utility window, in logical pixels (docs/20).
const WINDOW_W: f32 = 840.;
const WINDOW_H: f32 = 600.;

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        // Aqua Light only: no Geist, no dark mode, no theme switcher.
        if let Err(error) = silvestris::init(ThemePreference::explicit(ThemeId::AQUA_LIGHT), cx) {
            eprintln!("{error:#}");
            cx.quit();
            return;
        }
        // Keep Tab/Shift-Tab and Space working with command-backed controls.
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
        let options = silvestris::chrome::fixed_window_options("johjoh", bounds, cx);
        if let Err(error) = silvestris::chrome::open_window(options, cx, |window, cx| {
            let root = cx.new(|cx| Johjoh::new(window, cx));
            root.update(cx, |this, cx| this.register_commands(cx));
            root
        }) {
            eprintln!("cannot open the window: {error:#}");
            cx.quit();
            return;
        }
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use crate::app::{Johjoh, Page};
    use silvestris::test_support::scenario::Scenario;

    fn open() -> Scenario {
        let mut scenario = Scenario::new();
        scenario.open(Johjoh::new);
        scenario.update(|window, cx| {
            window
                .root::<Johjoh>()
                .flatten()
                .expect("root view")
                .update(cx, |this, cx| this.register_commands(cx));
        });
        scenario.draw();
        scenario
    }

    fn read<R>(scenario: &mut Scenario, f: impl FnOnce(&Johjoh) -> R) -> R {
        scenario.update(|window, cx| {
            let root = window.root::<Johjoh>().flatten().expect("root view");
            f(root.read(cx))
        })
    }

    fn set_page(scenario: &mut Scenario, page: Page) {
        scenario.update(|window, cx| {
            window
                .root::<Johjoh>()
                .flatten()
                .expect("root view")
                .update(cx, |this, cx| this.set_page(page, cx));
        });
        scenario.draw();
    }

    #[test]
    fn install_is_the_default_page_and_install_is_disabled_without_inputs() {
        let mut scenario = open();
        let (page, blocker) = read(&mut scenario, |s| (s.page, s.blocker().map(str::to_string)));
        assert_eq!(page, Page::Install);
        assert_eq!(blocker.as_deref(), Some("Add a game."));
    }

    #[test]
    fn log_is_reachable_and_the_selected_page_is_idempotent() {
        let mut scenario = open();
        set_page(&mut scenario, Page::Log);
        assert_eq!(read(&mut scenario, |s| s.page), Page::Log);
        // Selecting the already selected page is a no-op.
        set_page(&mut scenario, Page::Log);
        assert_eq!(read(&mut scenario, |s| s.page), Page::Log);
        set_page(&mut scenario, Page::Install);
        assert_eq!(read(&mut scenario, |s| s.page), Page::Install);
    }

    #[test]
    fn a_missing_rom_and_destination_block_install() {
        let mut scenario = open();
        let (blocker, verified, has_dest) = read(&mut scenario, |s| {
            (s.blocker().map(str::to_string), s.verified().count(), s.destination.is_some())
        });
        assert_eq!(blocker.as_deref(), Some("Add a game."));
        assert_eq!(verified, 0);
        assert!(!has_dest);
    }

    #[test]
    fn dropping_more_than_three_roms_cannot_start_more_than_three_checks() {
        let mut scenario = open();
        scenario.update(|window, cx| {
            window.root::<Johjoh>().flatten().expect("root view").update(cx, |this, cx| {
                let paths: Vec<std::path::PathBuf> =
                    (0..6).map(|i| std::path::PathBuf::from(format!("game-{i}.nds"))).collect();
                this.add_roms(paths, cx);
            });
        });
        assert_eq!(read(&mut scenario, |s| s.roms.len()), 3);
    }

    #[test]
    fn the_appliance_body_has_one_status_strip_and_no_log_pane() {
        let mut scenario = open();
        scenario.draw();
        let strip = scenario.bounds("status-strip");
        assert!((f32::from(strip.size.height) - 60.).abs() < 2.);
        assert!(scenario.try_bounds("sd-card").is_some());
        assert!(scenario.try_bounds("field-scale").is_some());
        assert!(scenario.try_bounds("install").is_some());
        assert!(scenario.try_bounds("log-page").is_none());
    }

    #[test]
    fn the_fixed_status_baseline_survives_every_supported_display_scale() {
        let mut scenario = open();
        for factor in [1.0, 1.25, 1.5, 2.0] {
            let window = scenario.active_window();
            scenario.app().simulate_window_scale_factor_change(window, factor);
            scenario.draw();
            let strip = scenario.bounds("status-strip");
            assert!(
                (f32::from(strip.size.height) - 60.).abs() < 2.,
                "status baseline moved at {factor}x"
            );
        }
    }

    #[test]
    fn display_scale_stays_at_the_default_without_a_kohjoh_game() {
        let mut scenario = open();
        assert!(!read(&mut scenario, |s| s.scale_availability().enabled));
        scenario.click("segment-scale-sharp-wide");
        assert_eq!(read(&mut scenario, |s| s.field_scale), johjoh_core::FieldScaleChoice::Original125);
    }
}
