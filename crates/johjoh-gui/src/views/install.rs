//! The Install page: one brushed-metal appliance, vertically centered.
//!
//! Geometry is fixed by `artwork::layout`: a 680 px parent holds a 460 × 200
//! tray, a 14 px gap, a 42 px engraved groove, a 14 px gap and a 150 px SD
//! card. The scaling row shares that parent's left edge; the status strip
//! spans the full body inside the 18 px inset.

use gpui::{div, prelude::*, px, AnyElement, Context, ExternalPaths, SharedString, Window};
use johjoh_core::FieldScaleChoice;
use silvestris::controls::{Button, ButtonStyle, ControlSize, Segment, SegmentMode, SegmentedControl};
use silvestris::convert::hsla;
use silvestris::ActiveTheme;

use crate::app::{self, Johjoh, Outcome, RomState, MAX_ROMS};
use crate::artwork::{self, layout, BrushedMetalSurface, CartState, ConnectorState};

const SEG_SHARP: &str = "scale-sharp-wide";
const SEG_ORIGINAL: &str = "scale-original-125";
const SEG_LARGE: &str = "scale-sharp-large";

pub fn render(app: &mut Johjoh, _window: &mut Window, cx: &mut Context<Johjoh>) -> impl IntoElement {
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
                info.game.profile().display.trim_start_matches("Pokémon ").to_string(),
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
                let remove_label = format!("Remove {caption_text}");
                c.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(4.))
                        .child(caption(&caption_text))
                        .child(
                            div()
                                .id(("remove-rom-a11y", id as usize))
                                .aria_label(SharedString::from(remove_label.clone()))
                                .child(
                                Button::new(("remove-rom", id as usize), "–")
                                    .style(ButtonStyle::Round)
                                    .size(ControlSize::Mini)
                                    .tooltip(remove_label)
                                    .on_click(cx.listener(move |view, _, _, cx| view.remove_rom(id, cx))),
                            ),
                        ),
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
        .child(BrushedMetalSurface::recessed_plate())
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
    let caption = if dest.is_some() { None } else { Some("Choose SD Card or Folder…") };
    let card = div()
        .id("sd-card")
        .debug_selector(|| "sd-card".to_string())
        .w(px(layout::SD_W))
        .flex_none()
        .cursor_pointer()
        .on_click(cx.listener(|view, _, window, cx| view.browse_destination(window, cx)))
        .child(artwork::sd_card(app.sd_image.clone(), caption, dest.is_some(), cx));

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
    let connector = artwork::connector(state, cx);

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
    let scale_row = div()
        .id("scale-row")
        .debug_selector(|| "scale-row".to_string())
        .h(px(layout::SCALE_H))
        .flex_none()
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(3.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().child("Display:"))
                .child(
                    div()
                        .debug_selector(|| "field-scale".to_string())
                        .child(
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
                            .on_select(cx.listener(|view: &mut Johjoh, id: &SharedString, _, cx| {
                                let choice = match &**id {
                                    SEG_SHARP => FieldScaleChoice::SharpWide,
                                    SEG_LARGE => FieldScaleChoice::SharpLarge,
                                    _ => FieldScaleChoice::Original125,
                                };
                                view.set_field_scale(choice, cx);
                            })),
                        ),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(theme.type_.size_small))
                        .text_color(hsla(theme.colors.text_secondary))
                        .child(app::scale_description(app.field_scale)),
                ),
        )
        .children(availability.note.map(|note| {
            div()
                .truncate()
                .text_size(px(theme.type_.size_small))
                .text_color(hsla(theme.colors.text_secondary))
                .child(note)
        }));

    // ---- Compact status/action strip: one surface, one action group -------
    let (primary, secondary, lamp) = app.status();
    // The sole progress() call in this view: the graphite status strip.
    let progress = if working { app.progress("status-progress", cx) } else { None };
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
                        .disabled(app.blocker().is_some())
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.start_install(window.window_handle(), cx, false)
                        })),
                )
                .into_any_element(),
        );
        // Open Folder — 8 px — the Install word + circular control as one.
        actions.push(div().flex().items_center().gap(px(8.)).children(group).into_any_element());
    }
    let status = artwork::status_display(&primary, secondary.as_deref(), lamp, progress, actions, cx);

    // ---- One appliance surface, vertically centered in the body ----------
    div()
        .id("install-page")
        .debug_selector(|| "install-page".to_string())
        .size_full()
        .relative()
        .child(BrushedMetalSurface::paint())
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
