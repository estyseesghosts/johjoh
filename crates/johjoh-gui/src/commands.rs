//! The one command registry and the two-item pictorial toolbar.

use gpui::{AppContext, Entity};
use silvestris::command::CommandRegistry;
use silvestris::icons::ConsumerArtwork;
use silvestris::toolbar::{Toolbar, ToolbarDisplayMode, ToolbarItem};

pub const VIEW_INSTALL: &str = "view.install";
pub const VIEW_LOG: &str = "view.log";

pub fn registry(cx: &mut gpui::App) -> Entity<CommandRegistry> {
    cx.new(|_| CommandRegistry::default())
}

/// A labelled, non-customizable toolbar with exactly the two appliance pages.
/// The toggles' checked state is published by `Johjoh`, not owned here.
pub fn toolbar(registry: Entity<CommandRegistry>) -> Toolbar {
    let install = ConsumerArtwork::with_state("Install", crate::artwork::install_icon);
    let log = ConsumerArtwork::with_state("Log", crate::artwork::log_icon);
    Toolbar::new(
        "johjoh-toolbar",
        "Johjoh",
        registry,
        vec![
            ToolbarItem::pictorial_toggle("view-install", "Install", VIEW_INSTALL, install),
            ToolbarItem::pictorial_toggle("view-log", "Log", VIEW_LOG, log),
        ],
    )
    .display_mode(ToolbarDisplayMode::IconAndLabel)
    .customizable(false)
}
