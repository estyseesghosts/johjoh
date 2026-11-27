//! The Install page: one deliberately composed device deck, not a form.

use gpui::{div, prelude::*, px, Context, ExternalPaths, Window};
use silvestris::controls::{Button, ButtonStyle, ControlSize};
use silvestris::convert::hsla;
use silvestris::ActiveTheme;

use crate::app::{file_name, Johjoh, Outcome, RomState};
use crate::artwork;

pub fn render(app: &mut Johjoh, _window: &mut Window, cx: &mut Context<Johjoh>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let working = app.busy();

    // ---- Cartridge region: verified games, then one add placeholder --------
    let mut carts = div().flex().items_end().gap(px(13.));
    for row in &app.roms {
        let id = row.id;
        let (title, verified, dim) = match &row.state {
            RomState::Verified(i) => (i.rom.to_string(), true, working),
            RomState::Checking(f) => (
                match f {
                    Some(f) => format!("Checking… {:.0}%", f * 100.0),
                    None => "Checking…".into(),
                },
                false,
                true,
            ),
            RomState::Failed(m) => (format!("{}: {}", file_name(&row.path), m), false, true),
        };
        let icon = row.icon.clone();
        carts = carts.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .child(artwork::cartridge(icon, &title, verified, dim, cx))
                .when(!working, |c| {
                    c.child(
                        Button::new(("remove-rom", id as usize), "Remove")
                            .size(ControlSize::Mini)
                            .on_click(cx.listener(move |view, _, _, cx| view.remove_rom(id, cx))),
                    )
                }),
        );
    }
    let verified_count = app.verified().count();
    if verified_count < 3 {
        carts = carts.child(
            div()
                .id("add-cartridge")
                .cursor_pointer()
                .on_click(cx.listener(|view, _, window, cx| view.browse_roms(window, cx)))
                .child(artwork::empty_cartridge(false, cx)),
        );
    }
    let focus = hsla(theme.colors.focus_ring);
    let rom_deck = div()
        .id("cartridge-deck")
        .w(px(500.))
        .h(px(330.))
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(hsla(theme.colors.separator).opacity(0.35))
        .rounded(px(4.))
        .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(focus))
        .on_drop(cx.listener(|view, paths: &ExternalPaths, _, cx| {
            view.add_roms(paths.paths().to_vec(), cx);
        }))
        .child(carts);

    // ---- SD card: the object itself is the destination affordance ----------
    let dest = app.destination.clone();
    let (card_name, card_path) = match &dest {
        Some(p) => (file_name(p), p.display().to_string()),
        None => ("Choose SD Card…".into(), "Files go to the folder you choose".into()),
    };
    let card = div()
        .id("sd-card")
        .w(px(220.))
        .h(px(330.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .on_click(cx.listener(|view, _, window, cx| view.browse_destination(window, cx)))
        .child(artwork::sd_card(&card_name, &card_path, dest.is_some(), cx));

    // ---- Connector ---------------------------------------------------------
    let success = matches!(app.outcome, Some(Outcome::Built(_)));
    let connector = artwork::connector(!app.blocker().is_some_and(|b| b == "Add a game." || b == "Choose an SD card."), success, cx);

    // ---- Recessed status display -------------------------------------------
    let (primary, secondary, lamp) = app.status();
    let progress = if working { app.progress(cx) } else { None };
    let status = artwork::status_display(&primary, secondary.as_deref(), lamp, progress, cx);

    // ---- The one action ----------------------------------------------------
    let action = if working {
        Button::new("cancel", "Cancel")
            .style(ButtonStyle::Push)
            .disabled(app.running.as_ref().is_some_and(|r| r.cancelling))
            .on_click(cx.listener(|view, _, _, cx| view.cancel_install(cx)))
    } else {
        Button::new("install", "Install")
            .style(ButtonStyle::InstallerContinue)
            .disabled(app.blocker().is_some())
            .on_click(cx.listener(|view, _, window, cx| view.start_install(window.window_handle(), cx, false)))
    };
    let open = match (&app.outcome, working) {
        (Some(Outcome::Built(report)), false) => {
            let path = report.destination.clone();
            Some(Button::new("open-folder", "Open Folder").on_click(move |_, _, cx| cx.open_with_system(&path)))
        }
        _ => None,
    };

    div()
        .id("install-page")
        .debug_selector(|| "install-page".to_string())
        .size_full()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(18.))
        .pt(px(14.))
        .pb(px(16.))
        .child(
            div()
                .flex()
                .gap(px(40.))
                .h(px(330.))
                .child(rom_deck)
                .child(connector)
                .child(card),
        )
        .child(status)
        .child(
            div()
                .flex_1()
                .flex()
                .items_end()
                .justify_end()
                .gap(px(10.))
                .children(open)
                .child(div().text_size(px(theme.type_.size_small)).text_color(hsla(theme.colors.text_secondary)).child("Install"))
                .child(action.min_width(120.)),
        )
}
