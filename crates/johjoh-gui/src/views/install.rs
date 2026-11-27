//! The Install page: one brushed-metal appliance deck, not a form.

use gpui::{div, prelude::*, px, AnyElement, Context, ExternalPaths, SharedString, Window};
use johjoh_core::FieldScaleChoice;
use silvestris::controls::{Button, ButtonStyle, ControlSize, Segment, SegmentMode, SegmentedControl};
use silvestris::convert::hsla;
use silvestris::ActiveTheme;

use crate::app::{Johjoh, Outcome, RomState, MAX_ROMS};
use crate::artwork::{self, BrushedMetalSurface, CartState, ConnectorState};

const SEG_SHARP: &str = "scale-sharp-wide";
const SEG_ORIGINAL: &str = "scale-original-125";
const SEG_LARGE: &str = "scale-sharp-large";

pub fn render(app: &mut Johjoh, _window: &mut Window, cx: &mut Context<Johjoh>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let working = app.busy();

    // ---- Cartridge rack: stable game order, then a single add slot --------
    let mut carts = div().flex().items_center().justify_center().gap(px(10.));
    for row in app.ordered_roms() {
        let id = row.id;
        let (caption, state) = match &row.state {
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
        carts = carts.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.))
                .child(artwork::cartridge(app.composites.image(id), &caption, state, working, cx))
                .when(!working, |c| {
                    c.child(
                        Button::new(("remove-rom", id as usize), "–")
                            .size(ControlSize::Mini)
                            .on_click(cx.listener(move |view, _, _, cx| view.remove_rom(id, cx))),
                    )
                }),
        );
    }
    if app.roms.len() < MAX_ROMS {
        carts = carts.child(
            div()
                .id("add-cartridge")
                .cursor_pointer()
                .on_click(cx.listener(|view, _, window, cx| view.browse_roms(window, cx)))
                .child(artwork::empty_cartridge(false, cx)),
        );
    }
    let focus = hsla(theme.colors.focus_ring);
    let rack = div()
        .relative()
        .w(px(470.))
        .h(px(300.))
        .flex_none()
        .child(BrushedMetalSurface::recessed_plate())
        .child(
            div()
                .relative()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(focus))
                .on_drop(cx.listener(|view, paths: &ExternalPaths, _, cx| {
                    view.add_roms(paths.paths().to_vec(), cx);
                }))
                .child(carts),
        )
        .child(
            div()
                .absolute()
                .bottom(px(4.))
                .left(px(8.))
                .text_size(px(theme.type_.size_small))
                .text_color(hsla(theme.colors.text_secondary).opacity(0.6))
                .child("johjoh"),
        );

    // ---- SD card: the object itself is the destination affordance --------
    let dest = app.destination.clone();
    let beneath = match &dest {
        Some(p) => p.display().to_string(),
        None => "Choose SD Card or Folder…".into(),
    };
    let card = div()
        .id("sd-card")
        .debug_selector(|| "sd-card".to_string())
        .w(px(160.))
        .cursor_pointer()
        .on_click(cx.listener(|view, _, window, cx| view.browse_destination(window, cx)))
        .child(artwork::sd_card(app.sd_image.clone(), &beneath, dest.is_some(), cx));

    // ---- One recessed transfer channel -----------------------------------
    let state = if working {
        ConnectorState::Installing
    } else if matches!(app.outcome, Some(Outcome::Built(_))) {
        ConnectorState::Success
    } else if app.blocker().is_some() {
        ConnectorState::Incomplete
    } else {
        ConnectorState::Ready
    };
    let channel_progress = if working && state == ConnectorState::Installing {
        app.progress("channel-progress", cx)
    } else {
        None
    };
    let connector = artwork::connector(state, channel_progress, cx);

    // ---- The one display option, directly under the mechanism ------------
    let availability = app.scale_availability();
    let selected = match app.field_scale {
        FieldScaleChoice::SharpWide => SEG_SHARP,
        FieldScaleChoice::Original125 => SEG_ORIGINAL,
        FieldScaleChoice::SharpLarge => SEG_LARGE,
    };
    let scale_row = div()
        .h(px(52.))
        .flex_none()
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(3.))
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
                    .min_segment_width(120.)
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
                .child(availability.note),
        );

    // ---- Compact status/action strip: one surface, one action -------------
    let (primary, secondary, lamp) = app.status();
    let progress = if working { app.progress("status-progress", cx) } else { None };
    let mut actions: Vec<AnyElement> = Vec::new();
    if let (Some(Outcome::Built(report)), false) = (&app.outcome, working) {
        let path = report.destination.clone();
        actions.push(
            Button::new("open-folder", "Open Folder")
                .size(ControlSize::Small)
                .on_click(move |_, _, cx| cx.open_with_system(&path))
                .into_any_element(),
        );
    }
    if working {
        actions.push(
            Button::new("cancel", "Cancel")
                .style(ButtonStyle::Push)
                .disabled(app.running.as_ref().is_some_and(|r| r.cancelling))
                .on_click(cx.listener(|view, _, _, cx| view.cancel_install(cx)))
                .into_any_element(),
        );
    } else {
        actions.push(
            div()
                .text_size(px(theme.type_.size_small))
                .text_color(hsla(theme.colors.text))
                .child("Install")
                .into_any_element(),
        );
        actions.push(
            Button::new("install", "Install")
                .style(ButtonStyle::InstallerContinue)
                .disabled(app.blocker().is_some())
                .on_click(cx.listener(|view, _, window, cx| view.start_install(window.window_handle(), cx, false)))
                .into_any_element(),
        );
    }
    let status = artwork::status_display(&primary, secondary.as_deref(), lamp, progress, actions, cx);

    // ---- One appliance surface; the metal is beneath everything ----------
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
                .gap(px(11.))
                .px(px(18.))
                .pt(px(12.))
                .pb(px(12.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(16.))
                        .h(px(300.))
                        .child(rack)
                        .child(connector)
                        .child(card),
                )
                .child(scale_row)
                .child(status),
        )
}
