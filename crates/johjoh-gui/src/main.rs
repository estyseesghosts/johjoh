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
