//! The Install page: one brushed-metal appliance, vertically centered.
//!
//! Geometry is fixed by `artwork::layout`: a 680 px parent holds a 460 × 200
//! tray, a 14 px gap, a 42 px engraved groove, a 14 px gap and a 150 px SD
//! card. The scaling row shares that parent's left edge; the status strip
//! spans the full body inside the 18 px inset.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    div, prelude::*, px, AnyElement, Context, ExternalPaths, MouseButton, SharedString, Window,
};
use johjoh_core::FieldScaleChoice;
use silvestris::controls::{
    tooltip, Button, ButtonStyle, ControlSize, Segment, SegmentMode, SegmentedControl,
};
use silvestris::convert::hsla;
use silvestris::ActiveTheme;

use crate::app::{self, Johjoh, Outcome, RomState, ScalePresentation, MAX_ROMS};
use crate::artwork::{self, layout, CartState, ConnectorState};

const SEG_SHARP: &str = "scale-sharp-wide";
const SEG_ORIGINAL: &str = "scale-original-125";
const SEG_LARGE: &str = "scale-sharp-large";

/// A restrained, unboxed `×` with a 24 × 24 hit area, hover, focus and an
/// accessible/tooltip name. The visible glyph stays about 12 px; no pill.
fn remove_control(
    id: u64,
    game: &str,
    window: &mut Window,
    cx: &mut Context<Johjoh>,
) -> AnyElement {
    let theme = cx.theme().clone();
    let label = format!("Remove {game}");
    let key = ("remove-rom", id as usize);
    let feedback = window.use_keyed_state(key, cx, |_, cx| {
        (cx.focus_handle().tab_stop(true), Rc::new(Cell::new(false)))
    });
    let (focus, pressed) = {
        let state = feedback.read(cx);
        (state.0.clone(), state.1.clone())
    };
    let focused = focus.is_focused(window);
    let ink = if focused || pressed.get() {
        theme.colors.focus_ring
    } else {
        theme.colors.text_secondary
    };
    let click_focus = focus.clone();
    let key_pressed = pressed.clone();
    let up_pressed = pressed.clone();
    let release_pressed = pressed.clone();
    let click_id = id;
    tooltip::attach(
        div()
            .id(key)
            .debug_selector(move || format!("remove-rom-{}", id))
            .role(gpui::Role::Button)
            .aria_label(SharedString::from(label.clone()))
            .track_focus(&focus)
            .w(px(24.))
            .h(px(24.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(3.))
            .hover(|el| el.bg(hsla(theme.colors.text).opacity(0.06)))
            .text_size(px(12.))
            .text_color(hsla(ink))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.focus(&click_focus, cx);
                pressed.set(true);
                window.refresh();
                cx.stop_propagation();
            })
            .on_mouse_up(MouseButton::Left, move |_, window, _| {
                if up_pressed.get() {
                    up_pressed.set(false);
                    window.refresh();
                }
            })
            .on_key_down(move |event, window, _| {
                if focus.is_focused(window)
                    && !window.default_prevented()
                    && !event.keystroke.modifiers.modified()
                    && matches!(event.keystroke.key.as_str(), "enter" | "space")
                {
                    key_pressed.set(true);
                    window.refresh();
                }
            })
            .on_key_up(move |_, window, _| {
                if release_pressed.get() {
                    release_pressed.set(false);
                    window.refresh();
                }
            })
            .on_click(cx.listener(move |view, _, _, cx| view.remove_rom(click_id, cx)))
            .child("×"),
        label,
    )
    .into_any_element()
}

pub fn render(app: &mut Johjoh, window: &mut Window, cx: &mut Context<Johjoh>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let working = app.busy();
    let drag_over = cx.has_active_drag();

    // ---- Cartridge rack: stable game order, then a single add slot --------
    // Slots are left-anchored at a fixed 10 px margin: adding the third game
    // must never move the first two or spread two cartridges across the tray.
    let mut carts = div().flex().items_center().gap(px(layout::SLOT_GAP));
    for row in app.ordered_roms() {
        let id = row.id;
        let (caption_text, state) = match &row.state {
            RomState::Verified(info) => (
                info.game
                    .profile()
                    .display
                    .trim_start_matches("Pokémon ")
                    .to_string(),
                CartState::Verified,
            ),
            RomState::Checking(progress) => (
                match progress {
                    Some(p) => format!("Checking… {:.0}%", p * 100.),
                    None => "Checking…".into(),
                },
                CartState::Checking,
            ),
            RomState::Failed => ("Check failed".into(), CartState::Failed),
        };
        let ink = match state {
            CartState::Verified => theme.colors.text,
            CartState::Checking => theme.colors.text_secondary,
            CartState::Failed => theme.colors.error,
        };
        let caption = |text: &str| {
            div()
                .w(px(artwork::composite::CARTRIDGE_SLOT as f32))
                .truncate()
                .text_center()
                .text_size(px(theme.type_.size_small))
                .text_color(hsla(ink))
                .child(SharedString::from(text.to_string()))
        };
        let slot = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(2.))
            .child(artwork::cartridge(app.composites.image(id), state, working))
            .when(!working, |c| {
                c.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(4.))
                        .child(caption(&caption_text))
                        .child(remove_control(id, &caption_text, window, cx)),
                )
            })
            .when(working, |c| c.child(caption(&caption_text)));
        carts = carts.child(slot);
    }
    if app.roms.len() < MAX_ROMS {
        carts = carts.child(
            div()
                .id("add-cartridge")
                .cursor_pointer()
                .on_click(cx.listener(|view, _, window, cx| view.browse_roms(window, cx)))
                .child(artwork::empty_cartridge(drag_over, cx)),
        );
    }
    let rack = div()
        .id("cartridge-rack")
        .debug_selector(|| "cartridge-rack".to_string())
        .relative()
        .w(px(layout::RACK_W))
        .h(px(layout::RACK_H))
        .flex_none()
        // Invisible geometry only: no background, border or inset panel.
        .child(
            div()
                .relative()
                .size_full()
                .flex()
                .items_center()
                .justify_start()
                .pl(px(layout::SLOT_GAP))
                .on_drop(cx.listener(|view, paths: &ExternalPaths, _, cx| {
                    view.add_roms(paths.paths().to_vec(), cx);
                }))
                .child(carts),
        );

    // ---- SD card: the object itself is the destination affordance --------
    let dest = app.destination.clone();
    let caption = if dest.is_some() {
        None
    } else {
        Some("Choose SD Card or Folder…")
    };
    let card_base = div()
        .id("sd-card")
        .debug_selector(|| "sd-card".to_string())
        .w(px(layout::SD_W))
        .flex_none()
        .cursor_pointer()
        .on_click(cx.listener(|view, _, window, cx| view.browse_destination(window, cx)))
        .child(artwork::sd_card(
            app.sd_image.clone(),
            caption,
            dest.is_some(),
            cx,
        ));
    let card: AnyElement = match &dest {
        Some(path) => {
            let full = format!("Destination: {}", path.display());
            tooltip::attach(card_base.aria_label(SharedString::from(full.clone())), full)
                .into_any_element()
        }
        None => card_base
            .aria_label(SharedString::from("Choose SD Card or Folder"))
            .into_any_element(),
    };

    // ---- One recessed transfer groove, never a second progress bar --------
    let state = if working {
        ConnectorState::Installing
    } else if matches!(app.outcome, Some(Outcome::Built(_))) {
        ConnectorState::Success
    } else if app.blocker().is_some() {
        ConnectorState::Incomplete
    } else {
        ConnectorState::Ready
    };
    let connector = artwork::connector(state);

    // ---- The mechanism: fixed widths, fixed gaps, no flex_1 --------------
    let device_row = div()
        .id("device-row")
        .debug_selector(|| "device-row".to_string())
        .w(px(layout::CONTENT_W))
        .h(px(layout::DEVICE_ROW_H))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(rack)
        .child(div().w(px(layout::ROW_GAP)).flex_none())
        .child(connector)
        .child(div().w(px(layout::ROW_GAP)).flex_none())
        .child(card);

    // ---- The one display option, directly under the mechanism ------------
    let availability = app.scale_availability();
    let selected = match app.field_scale {
        FieldScaleChoice::SharpWide => SEG_SHARP,
        FieldScaleChoice::Original125 => SEG_ORIGINAL,
        FieldScaleChoice::SharpLarge => SEG_LARGE,
    };
    let first_line: AnyElement = match availability.presentation {
        ScalePresentation::NoGames => div().h(px(24.)).into_any_element(),
        ScalePresentation::SinjohOnly => div()
            .h(px(24.))
            .flex()
            .items_center()
            .text_color(hsla(theme.colors.text))
            .child("Platinum uses its standard display.")
            .into_any_element(),
        ScalePresentation::Kohjoh | ScalePresentation::Mixed => div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().child("Display:"))
            .child(
                div().debug_selector(|| "field-scale".to_string()).child(
                    SegmentedControl::new(
                        "field-scale",
                        "Overworld display scale",
                        vec![
                            Segment::new(SEG_SHARP, "1×"),
                            Segment::new(SEG_ORIGINAL, "1.25×"),
                            Segment::new(SEG_LARGE, "2×"),
                        ],
                    )
                    .mode(SegmentMode::SelectOne)
                    .selected(selected)
                    .disabled(!availability.enabled)
                    .min_segment_width(63.)
                    .on_select(cx.listener(
                        |view: &mut Johjoh, id: &SharedString, _, cx| {
                            let choice = match &**id {
                                SEG_SHARP => FieldScaleChoice::SharpWide,
                                SEG_LARGE => FieldScaleChoice::SharpLarge,
                                _ => FieldScaleChoice::Original125,
                            };
                            view.set_field_scale(choice, cx);
                        },
                    )),
                ),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(theme.type_.size_small))
                    .text_color(hsla(theme.colors.text_secondary))
                    .child(app::scale_description(app.field_scale)),
            )
            .into_any_element(),
    };
    let scale_row = div()
        .id("scale-row")
        .debug_selector(|| "scale-row".to_string())
        .h(px(layout::SCALE_H))
        .flex_none()
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(3.))
        .child(first_line)
        .children(availability.note.map(|note| {
            div()
                .truncate()
                .text_size(px(theme.type_.size_small))
                .text_color(hsla(theme.colors.text_secondary))
                .child(note)
        }));

    // ---- Compact status/action strip: one surface, one action group -------
    let (primary, secondary) = app.status();
    let blocked = app.blocker().is_some();
    // The sole progress() call in the whole application: the action area.
    let progress = if working {
        app.progress("status-progress", cx)
    } else {
        None
    };
    let mut actions: Vec<AnyElement> = Vec::new();
    if working {
        actions.push(
            Button::new("cancel", "Cancel")
                .style(ButtonStyle::Push)
                .disabled(app.running.as_ref().is_some_and(|r| r.cancelling))
                .on_click(cx.listener(|view, _, _, cx| view.cancel_install(cx)))
                .into_any_element(),
        );
    } else {
        let mut group: Vec<AnyElement> = Vec::new();
        if let Some(Outcome::Built(report)) = &app.outcome {
            let path = report.destination.clone();
            group.push(
                Button::new("open-folder", "Open Folder")
                    .size(ControlSize::Small)
                    .style(ButtonStyle::Push)
                    .on_click(move |_, _, cx| cx.open_with_system(&path))
                    .into_any_element(),
            );
        }
        group.push(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(theme.type_.size_small))
                        .text_color(hsla(theme.colors.text))
                        .child("Install"),
                )
                .child(
                    Button::new("install", "Install")
                        .style(ButtonStyle::InstallerContinue)
                        .default_button(!blocked)
                        .disabled(blocked)
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.start_install(window.window_handle(), cx, false)
                        })),
                )
                .into_any_element(),
        );
        // Open Folder — 8 px — the Install word + circular control as one.
        actions.push(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .children(group)
                .into_any_element(),
        );
    }
    let status = artwork::status_display(&primary, secondary.as_deref(), progress, actions, cx);

    // ---- One appliance surface, vertically centered in the body ----------
    div()
        .id("install-page")
        .debug_selector(|| "install-page".to_string())
        .size_full()
        .relative()
        .child(
            div()
                .relative()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.))
                .px(px(layout::INSET))
                .py(px(12.))
                .child(
                    div()
                        .w(px(layout::CONTENT_W))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(10.))
                        .child(device_row)
                        .child(scale_row),
                )
                .child(status),
        )
}
