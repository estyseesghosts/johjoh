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

    fn read<R>(scenario: &Scenario, root: &gpui::Entity<Johjoh>, f: impl FnOnce(&Johjoh) -> R) -> R {
        scenario.app().update(|cx| f(root.read(cx)))
    }

    fn open() -> (Scenario, gpui::Entity<Johjoh>) {
        let mut scenario = Scenario::new();
        let handle = scenario.open(Johjoh::new);
        let root = scenario.update(|_, cx| handle.root(cx).expect("root view"));
        scenario.update(|_, cx| root.update(cx, |this, cx| this.register_commands(cx)));
        scenario.draw();
        (scenario, root)
    }

    #[test]
    fn install_is_the_default_page_and_install_is_disabled_without_inputs() {
        let (mut scenario, root) = open();
        let (page, blocker) = read(&scenario, &root, |s| (s.page, s.blocker().map(str::to_string)));
        assert_eq!(page, Page::Install);
        assert_eq!(blocker.as_deref(), Some("Add a game."));
        assert!(scenario.try_bounds("install-page").is_some());
        assert!(scenario.try_bounds("log-page").is_none());
    }

    #[test]
    fn log_is_reachable_and_the_selected_page_is_idempotent() {
        let (mut scenario, root) = open();
        scenario.update(|_, cx| root.update(cx, |this, cx| this.set_page(Page::Log, cx)));
        scenario.draw();
        assert_eq!(read(&scenario, &root, |s| s.page), Page::Log);
        assert!(scenario.try_bounds("log-page").is_some());
        assert!(scenario.try_bounds("install-page").is_none());
        // Selecting the already selected page is a no-op.
        scenario.update(|_, cx| root.update(cx, |this, cx| this.set_page(Page::Log, cx)));
        scenario.draw();
        assert_eq!(read(&scenario, &root, |s| s.page), Page::Log);
        scenario.update(|_, cx| root.update(cx, |this, cx| this.set_page(Page::Install, cx)));
        scenario.draw();
        assert_eq!(read(&scenario, &root, |s| s.page), Page::Install);
    }

    #[test]
    fn a_missing_rom_and_destination_block_install() {
        let (scenario, root) = open();
        let (blocker, verified, has_dest) = read(&scenario, &root, |s| {
            (s.blocker().map(str::to_string), s.verified().count(), s.destination.is_some())
        });
        assert_eq!(blocker.as_deref(), Some("Add a game."));
        assert_eq!(verified, 0);
        assert!(!has_dest);
    }
}
