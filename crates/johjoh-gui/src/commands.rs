//! The command registry and a small Johjoh-owned pictorial toolbar view.
//!
//! The supplied artwork and all command state remain exactly as before; only
//! the selected bevel is replaced. Pinned Silvestris's `ToolbarIconButton`
//! hard-codes its dark textured selected treatment, so the two page toggles
//! are presented locally inside `WindowFrame::toolbar(...)` (see
//! docs/SILVESTRIS-UPGRADE-TICKET.MD). Clicks and keys invoke the same registry
//! commands as menus and shortcuts; there is no second page-state system.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    div, prelude::*, px, AnyElement, App, AppContext, Entity, MouseButton, SharedString, Window,
};
use silvestris::command::CommandRegistry;
use silvestris::controls::tooltip;
use silvestris::core::command::CommandId;
use silvestris::icons::{ConsumerArtwork, PictorialState};
use silvestris::toolbar::{Toolbar, ToolbarDisplayMode};
use silvestris::ActiveTheme;

pub const VIEW_INSTALL: &str = "view.install";
pub const VIEW_LOG: &str = "view.log";

pub fn registry(cx: &mut gpui::App) -> Entity<CommandRegistry> {
    cx.new(|_| CommandRegistry::default())
}

/// The standard toolbar, retained as the authoritative Aqua height source.
pub fn toolbar(registry: Entity<CommandRegistry>) -> Toolbar {
    Toolbar::new("johjoh-toolbar", "Johjoh", registry, vec![])
        .display_mode(ToolbarDisplayMode::IconAndLabel)
        .customizable(false)
}

fn artwork() -> [(&'static str, &'static str, &'static str, ConsumerArtwork); 2] {
    [
        (
            "view-install",
            "Install",
            VIEW_INSTALL,
            ConsumerArtwork::with_state("Install", crate::artwork::install_icon),
        ),
        (
            "view-log",
            "Log",
            VIEW_LOG,
            ConsumerArtwork::with_state("Log", crate::artwork::log_icon),
        ),
    ]
}

struct PictorialItem {
    id: &'static str,
    label: &'static str,
    command: &'static str,
    artwork: ConsumerArtwork,
}

fn pictorial_item(
    item: PictorialItem,
    registry: Entity<CommandRegistry>,
    height: f32,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let PictorialItem {
        id,
        label,
        command,
        artwork,
    } = item;
    let theme = cx.theme().clone();
    let command_id: CommandId = command.into();
    let descriptor = registry.read(cx).descriptors().get(&command_id).cloned();
    let enabled = descriptor.as_ref().is_some_and(|d| d.enabled);
    let checked = descriptor.as_ref().is_some_and(|d| d.checked);
    let tooltip_text: String = descriptor
        .as_ref()
        .and_then(|d| d.tooltip.clone())
        .unwrap_or_else(|| format!("{label} page"));

    let feedback = window.use_keyed_state(id, cx, |_, cx| {
        (cx.focus_handle().tab_stop(true), Rc::new(Cell::new(false)))
    });
    let (focus, pressed) = {
        let state = feedback.read(cx);
        (state.0.clone(), state.1.clone())
    };
    if !enabled {
        pressed.set(false);
    }
    let state = PictorialState {
        enabled,
        active_window: window.is_window_active(),
        pressed: pressed.get(),
        selected: checked,
    };
    let art = artwork.stateful_toolbar_element(state, window, cx);
    let ink = if enabled && state.active_window {
        theme.colors.text
    } else {
        theme.colors.text_disabled
    };
    let aria = if checked {
        format!("{label}, selected")
    } else {
        label.to_string()
    };

    let click_registry = registry.clone();
    let click_command = command_id.clone();
    let click_focus = focus.clone();
    let click_pressed = pressed.clone();
    let key_pressed = pressed.clone();
    let up_pressed = pressed.clone();
    let release_pressed = pressed.clone();
    let focused = focus.is_focused(window);
    let focus_or_pressed = focused || pressed.get();
    let selected_ink = theme.colors.text;

    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .role(gpui::Role::Button)
        .aria_label(SharedString::from(aria))
        .occlude()
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(height))
        .w(px(52.))
        .font_family(theme.type_.ui)
        .text_size(px(theme.type_.size_regular))
        .text_color(silvestris::convert::hsla(ink))
        .when(enabled, |el| {
            tooltip::attach(el.track_focus(&focus), tooltip_text.clone())
        })
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            if enabled {
                window.focus(&click_focus, cx);
                click_pressed.set(true);
                window.refresh();
            }
            cx.stop_propagation();
        })
        .on_mouse_up(MouseButton::Left, move |_, window, _| {
            if up_pressed.get() {
                up_pressed.set(false);
                window.refresh();
            }
        })
        .when(enabled, |el| {
            let key_focus = focus.clone();
            el.on_key_down(move |event, window, _| {
                if !key_focus.is_focused(window) {
                    return;
                }
                if !window.default_prevented()
                    && !event.keystroke.modifiers.modified()
                    && matches!(event.keystroke.key.as_str(), "enter" | "space")
                {
                    key_pressed.set(true);
                    window.refresh();
                }
            })
        })
        .on_key_up(move |_, window, _| {
            if release_pressed.get() {
                release_pressed.set(false);
                window.refresh();
            }
        })
        .when(enabled, |el| {
            el.on_click(move |_, window, cx| {
                pressed.set(false);
                window.refresh();
                cx.stop_propagation();
                CommandRegistry::invoke(&click_registry, &click_command, window, cx);
            })
        })
        // Shallow inset instead of Silvestris's nearly black selected bevel.
        .when(checked && enabled, |el| {
            el.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(4.))
                    .bg(silvestris::convert::hsla(selected_ink).opacity(0.07))
                    .border_1()
                    .border_color(silvestris::convert::hsla(selected_ink).opacity(0.11)),
            )
        })
        .when(focus_or_pressed, |el| {
            el.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(silvestris::convert::hsla(theme.colors.focus_ring).opacity(0.65)),
            )
        })
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(32.))
                .h(px(32.))
                .child(art),
        )
        .child(
            div()
                .w_full()
                .h(px((height - 32.).max(0.)))
                .line_height(px((height - 32.).max(0.)))
                .text_align(gpui::TextAlign::Center)
                .whitespace_nowrap()
                .child(label),
        )
        .into_any_element()
}

/// The wrapper mounted with `WindowFrame::toolbar(element, height)`.
pub fn toolbar_surface(
    registry: Entity<CommandRegistry>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let height = toolbar(registry.clone()).height(cx);
    let mut row = div()
        .relative()
        .size_full()
        .flex()
        .flex_none()
        .items_center()
        .pl(px(10.))
        .child(crate::artwork::BrushedMetalSurface::toolbar_grain());
    for (id, label, command, art) in artwork() {
        row = row.child(pictorial_item(
            PictorialItem {
                id,
                label,
                command,
                artwork: art,
            },
            registry.clone(),
            height,
            window,
            cx,
        ));
    }
    row.child(crate::artwork::BrushedMetalSurface::separator_cover(
        window, cx,
    ))
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_page_commands_are_the_only_toolbar_items() {
        let items = artwork();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].2, VIEW_INSTALL);
        assert_eq!(items[1].2, VIEW_LOG);
    }
}
