//! App-owned drawings: toolbar pictograms, cartridges, SD card, connector and
//! the recessed status display. These are Johjoh's identity; the surrounding
//! window chrome and controls stay Silvestris's.
//!
//! All artwork is designed for its exact slot size (toolbar 32x32). One light
//! source from above, straight-on shelf perspective, consistent material
//! weight. Blue/green is reserved for readiness/success.

pub mod assets;

use std::sync::Arc;

use gpui::{div, img, prelude::*, px, AnyElement, App, Hsla, Image, SharedString, Window};
use silvestris::convert::hsla;
use silvestris::core::Rgba8;
use silvestris::icons::PictorialState;
use silvestris::ActiveTheme;

const CHARCOAL: [u8; 4] = [62, 66, 72, 255];
const EDGE: [u8; 4] = [26, 29, 33, 255];
const LABEL: [u8; 4] = [242, 240, 232, 255];
const GRAPHITE: [u8; 4] = [78, 90, 102, 255];

fn rgba(c: [u8; 4], a: f32) -> Hsla {
    let mut h = hsla(Rgba8 { r: c[0], g: c[1], b: c[2], a: c[3] });
    h.a *= a;
    h
}

fn state_alpha(s: PictorialState) -> f32 {
    if !s.enabled {
        0.55
    } else if !s.active_window {
        0.35
    } else if s.pressed {
        0.82
    } else {
        1.0
    }
}

/// Tiny straight-on charcoal NDS cartridge paired with a blue-grey SD card.
pub fn install_icon(state: PictorialState, _window: &mut Window, cx: &mut App) -> impl IntoElement {
    let a = state_alpha(state);
    let _t = cx.theme();
    div()
        .w(px(32.))
        .h(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(1.))
        .child(
            div()
                .w(px(17.))
                .h(px(22.))
                .rounded(px(2.))
                .border_1()
                .border_color(rgba(EDGE, a))
                .bg(rgba(CHARCOAL, a))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(11.))
                        .h(px(12.))
                        .rounded(px(1.))
                        .bg(rgba(LABEL, a))
                        .child(div().ml(px(3.)).mt(px(2.)).w(px(4.)).h(px(4.)).rounded(px(1.)).bg(rgba(GRAPHITE, a))),
                ),
        )
        .child(
            div()
                .w(px(10.))
                .h(px(14.))
                .rounded(px(1.))
                .border_1()
                .border_color(rgba(EDGE, a))
                .bg(rgba(GRAPHITE, a))
                .flex()
                .items_center()
                .justify_center()
                .child(div().w(px(4.)).h(px(2.)).bg(rgba(EDGE, a))),
        )
}

/// A small off-white log sheet with restrained dark lines and a status mark.
pub fn log_icon(state: PictorialState, _window: &mut Window, cx: &mut App) -> impl IntoElement {
    let a = state_alpha(state);
    let _t = cx.theme();
    let mut lines = div().flex().flex_col().gap(px(2.)).mt(px(3.));
    for w in [12.0, 10.0, 12.0] {
        lines = lines.child(div().w(px(w)).h(px(1.)).bg(rgba(EDGE, a)));
    }
    div()
        .w(px(32.))
        .h(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(19.))
                .h(px(24.))
                .rounded(px(1.))
                .border_1()
                .border_color(rgba(EDGE, a))
                .bg(rgba(LABEL, a))
                .flex()
                .flex_col()
                .items_center()
                .child(lines)
                .child(div().mt(px(2.)).w(px(3.)).h(px(3.)).rounded_full().bg(rgba([36, 120, 210, 255], a))),
        )
}

/// The visible cartridge body is a fixed 126x112; label 76x76 with the
/// 64x64 ROM icon optically centred. `icon` is already NN-scaled to 64x64.
pub fn cartridge(icon: Option<Arc<Image>>, title: &str, verified: bool, dim: bool, cx: &mut App) -> AnyElement {
    let t = cx.theme().clone();
    let a = if dim { 0.55 } else { 1.0 };
    let label_fill = if verified { rgba(LABEL, a) } else { rgba([180, 182, 184, 255], a) };
    let mut body = div()
        .w(px(126.))
        .h(px(112.))
        .rounded(px(5.))
        .border_1()
        .border_color(rgba(EDGE, a))
        .bg(rgba(CHARCOAL, a))
        .flex()
        .flex_col()
        .items_center()
        // subtle top highlight and upper chamfer notch
        .child(div().w(px(96.)).h(px(2.)).mt(px(4.)).rounded(px(1.)).bg(rgba([112, 118, 126, 255], a)))
        .child(div().w(px(18.)).h(px(4.)).mt(px(2.)).rounded(px(1.)).bg(rgba(EDGE, a)));
    body = body.child(
        div()
            .w(px(76.))
            .h(px(76.))
            .mt(px(4.))
            .rounded(px(2.))
            .border_1()
            .border_color(rgba(EDGE, a))
            .bg(label_fill)
            .flex()
            .items_center()
            .justify_center()
            .children(icon.map(|i| img(i).w(px(64.)).h(px(64.)))),
    );
    body.child(
        div()
            .mt(px(3.))
            .w(px(110.))
            .truncate()
            .text_center()
            .text_size(px(t.type_.size_small))
            .text_color(rgba(LABEL, a))
            .child(SharedString::from(title.to_string())),
    )
    .into_any_element()
}

/// Empty/add cartridge: a dim silhouette with a small Drop ROM label.
pub fn empty_cartridge(drag_over: bool, cx: &mut App) -> AnyElement {
    let t = cx.theme().clone();
    let edge = if drag_over { hsla(t.colors.focus_ring) } else { rgba(EDGE, 0.55) };
    div()
        .w(px(126.))
        .h(px(112.))
        .rounded(px(5.))
        .border_1()
        .border_color(edge)
        .bg(rgba(CHARCOAL, 0.45))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(76.))
                .h(px(62.))
                .rounded(px(2.))
                .border_1()
                .border_dashed()
                .border_color(edge)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(t.type_.size_small))
                .text_color(rgba(LABEL, 0.8))
                .child("Drop ROM"),
        )
        .into_any_element()
}

/// The SD card is the destination affordance. It never changes size.
pub fn sd_card(name: &str, path: &str, chosen: bool, cx: &mut App) -> AnyElement {
    let t = cx.theme().clone();
    let a = if chosen { 1.0 } else { 0.55 };
    div()
        .w(px(170.))
        .h(px(135.))
        .rounded_tr(px(18.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgba(EDGE, a))
        .bg(rgba(GRAPHITE, a))
        .flex()
        .flex_col()
        .items_center()
        .pt(px(16.))
        .child(div().w(px(30.)).h(px(6.)).rounded(px(1.)).bg(rgba(EDGE, a)))
        .child(
            div()
                .mt(px(12.))
                .w(px(140.))
                .truncate()
                .text_center()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgba(LABEL, a))
                .child(SharedString::from(name.to_string())),
        )
        .child(
            div()
                .w(px(140.))
                .truncate()
                .text_center()
                .text_size(px(t.type_.size_small))
                .text_color(rgba(LABEL, a * 0.8))
                .child(SharedString::from(path.to_string())),
        )
        .into_any_element()
}

/// A quiet source → destination connector. Grey until ready, blue when ready,
/// green on success. No animation, no glowing cable.
pub fn connector(ready: bool, success: bool, cx: &mut App) -> AnyElement {
    let t = cx.theme().clone();
    let color = if success {
        hsla(t.colors.success)
    } else if ready {
        hsla(t.colors.focus_ring)
    } else {
        rgba([150, 155, 160, 255], 1.0)
    };
    div()
        .w(px(40.))
        .h(px(16.))
        .mt(px(44.))
        .flex()
        .items_center()
        .child(div().w(px(26.)).h(px(2.)).bg(color))
        .child(div().text_color(color).child("›"))
        .into_any_element()
}

/// Recessed graphite machine readout: a fixed baseline, lamp on the left.
pub fn status_display(primary: &str, secondary: Option<&str>, lamp: Lamp, progress: Option<AnyElement>, cx: &mut App) -> AnyElement {
    let t = cx.theme().clone();
    let color = match lamp {
        Lamp::Neutral => rgba([150, 155, 160, 255], 1.0),
        Lamp::Amber => rgba([214, 158, 46, 255], 1.0),
        Lamp::Green => hsla(t.colors.success),
        Lamp::Red => hsla(t.colors.error),
    };
    div()
        .w_full()
        .h(px(76.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgba(EDGE, 1.0))
        .bg(rgba([52, 60, 68, 255], 1.0))
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(14.))
        .child(div().w(px(10.)).h(px(10.)).rounded_full().bg(color).flex_none())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .justify_center()
                .child(
                    div()
                        .truncate()
                        .text_color(rgba([236, 240, 242, 255], 1.0))
                        .child(SharedString::from(primary.to_string())),
                )
                .children(secondary.map(|s| {
                    div()
                        .truncate()
                        .text_size(px(t.type_.size_small))
                        .text_color(rgba([180, 190, 198, 255], 1.0))
                        .child(SharedString::from(s.to_string()))
                })),
        )
        .children(progress.map(|p| div().w(px(180.)).flex_none().child(p)))
        .into_any_element()
}

#[derive(Clone, Copy)]
pub enum Lamp {
    Neutral,
    Amber,
    Green,
    Red,
}
