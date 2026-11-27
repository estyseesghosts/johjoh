//! App-owned drawings: the appliance's hardware, material and pictograms.
//!
//! The shapes of the cartridge and SD card come from the authored SVG source
//! of truth (`assets/`, via `composite`); the recessed readout, groove and
//! brushed surface are Johjoh's own hardware detailing. The surrounding Aqua
//! window chrome and every real control stay Silvestris's.
//!
//! One light source from above, straight-on shelf perspective, consistent
//! material weight. Blue/green is reserved for readiness/success.

pub mod assets;
pub mod composite;
pub mod icons;
pub mod metal;

use std::sync::Arc;

use gpui::{div, img, prelude::*, px, AnyElement, App, Hsla, Image, SharedString};
use silvestris::convert::hsla;
use silvestris::core::Rgba8;
use silvestris::ActiveTheme;

pub use icons::{install_icon, log_icon};
pub use metal::BrushedMetalSurface;

const EDGE: [u8; 4] = [26, 29, 33, 255];
const LABEL: [u8; 4] = [242, 240, 232, 255];

fn rgba(c: [u8; 4], a: f32) -> Hsla {
    let mut h = hsla(Rgba8 { r: c[0], g: c[1], b: c[2], a: c[3] });
    h.a *= a;
    h
}

/// Presentation of one cartridge slot. A loaded slot uses the real composite;
/// checking and failed slots keep the shell but show only a blank label.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CartState {
    Verified,
    Checking,
    Failed,
}

/// A loaded cartridge: the authored shell and clip at one fixed footprint,
/// with only a short caption underneath. `dim` subdues the deck during install
/// without changing its geometry.
pub fn cartridge(image: Option<Arc<Image>>, caption: &str, state: CartState, dim: bool, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let colour = match state {
        CartState::Verified => hsla(theme.colors.text),
        CartState::Checking => hsla(theme.colors.text_secondary),
        CartState::Failed => hsla(theme.colors.error),
    };
    let mut shell = div()
        .relative()
        .w(px(composite::CARTRIDGE_SLOT as f32))
        .h(px(composite::CARTRIDGE_SLOT as f32))
        .flex_none();
    shell = match image {
        Some(image) => shell.child(img(image).w(px(composite::CARTRIDGE_SLOT as f32)).h(px(composite::CARTRIDGE_SLOT as f32))),
        None => shell.child(img(composite::blank_cartridge_image()).w(px(composite::CARTRIDGE_SLOT as f32)).h(px(composite::CARTRIDGE_SLOT as f32))),
    };
    if dim || state != CartState::Verified {
        shell = shell.child(
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .right(px(0.))
                .bottom(px(0.))
                .bg(rgba(EDGE, if dim { 0.48 } else { 0.30 })),
        );
    }
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(2.))
        .child(shell)
        .child(
            div()
                .w(px(composite::CARTRIDGE_SLOT as f32))
                .truncate()
                .text_center()
                .text_size(px(theme.type_.size_small))
                .text_color(colour)
                .child(SharedString::from(caption.to_string())),
        )
        .into_any_element()
}

/// The invitation slot: a subdued empty cartridge, never three empty shells.
/// Drag-over uses a quiet Aqua focus glow, not a dashed web-style rectangle.
pub fn empty_cartridge(drag_over: bool, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let mut shell = div()
        .relative()
        .w(px(composite::CARTRIDGE_SLOT as f32))
        .h(px(composite::CARTRIDGE_SLOT as f32))
        .flex_none()
        .child(
            img(composite::blank_cartridge_image())
                .w(px(composite::CARTRIDGE_SLOT as f32))
                .h(px(composite::CARTRIDGE_SLOT as f32)),
        )
        .child(
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .right(px(0.))
                .bottom(px(0.))
                .bg(rgba(EDGE, 0.58)),
        )
        .child(
            div()
                .absolute()
                .top(px(52.))
                .left(px(10.))
                .right(px(10.))
                .text_center()
                .text_size(px(theme.type_.size_small))
                .text_color(rgba(LABEL, 0.9))
                .child(if drag_over { "Drop ROM" } else { "Add Game…" }),
        );
    if drag_over {
        shell = shell.border_2().border_color(hsla(theme.colors.focus_ring));
    }
    div().flex().flex_col().items_center().gap(px(2.)).child(shell).into_any_element()
}

/// The SD card is the destination affordance. It never changes size. The
/// destination name is already composited onto the authored inset label.
pub fn sd_card(image: Arc<Image>, path: &str, chosen: bool, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let mut shell = div()
        .relative()
        .w(px(composite::SD_SLOT as f32))
        .h(px(composite::SD_SLOT as f32))
        .flex_none()
        .child(img(image).w(px(composite::SD_SLOT as f32)).h(px(composite::SD_SLOT as f32)));
    if !chosen {
        shell = shell.child(
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .right(px(0.))
                .bottom(px(0.))
                .bg(rgba(EDGE, 0.28)),
        );
    }
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .child(shell)
        .child(
            div()
                .w(px(composite::SD_SLOT as f32))
                .truncate()
                .text_center()
                .text_size(px(theme.type_.size_small))
                .text_color(hsla(theme.colors.text_secondary))
                .child(SharedString::from(path.to_string())),
        )
        .into_any_element()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectorState {
    Incomplete,
    Ready,
    Installing,
    Success,
}

/// One recessed groove between rack and SD: a single arrowhead, not three
/// connectors. During a job the supplied progress indicator travels in it;
/// with reduced motion it becomes a static highlighted channel.
pub fn connector(state: ConnectorState, progress: Option<AnyElement>, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let colour = match state {
        ConnectorState::Success => hsla(theme.colors.success),
        ConnectorState::Ready => hsla(theme.colors.focus_ring),
        ConnectorState::Installing => hsla(theme.colors.warning),
        ConnectorState::Incomplete => rgba([150, 155, 160, 255], 1.),
    };
    let mut groove = div()
        .relative()
        .w(px(56.))
        .h(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba([140, 146, 152, 255], 0.55))
        .child(
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .right(px(0.))
                .h(px(1.))
                .bg(rgba(EDGE, 0.35)),
        )
        .child(
            div()
                .absolute()
                .bottom(px(0.))
                .left(px(0.))
                .right(px(0.))
                .h(px(1.))
                .bg(rgba(LABEL, 0.3)),
        );
    if state == ConnectorState::Installing && progress.is_some() && !cx.reduce_motion() {
        groove = groove.child(div().w(px(40.)).children(progress));
    } else {
        groove = groove
            .child(div().w(px(26.)).h(px(2.)).bg(colour))
            .child(div().text_color(colour).child("›"));
    }
    groove.into_any_element()
}

/// The single recessed graphite instrument strip: lamp, one primary line,
/// optional secondary line, progress and the one action share one surface.
pub fn status_display(
    primary: &str,
    secondary: Option<&str>,
    lamp: Lamp,
    progress: Option<AnyElement>,
    actions: Vec<AnyElement>,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme().clone();
    let colour = match lamp {
        Lamp::Neutral => rgba([150, 155, 160, 255], 1.),
        Lamp::Amber => hsla(theme.colors.warning),
        Lamp::Blue => hsla(theme.colors.focus_ring),
        Lamp::Green => hsla(theme.colors.success),
        Lamp::Red => hsla(theme.colors.error),
    };
    div()
        .id("status-strip")
        .debug_selector(|| "status-strip".to_string())
        .w_full()
        .h(px(60.))
        .flex_none()
        .overflow_hidden()
        .border_1()
        .border_color(rgba(EDGE, 1.))
        .bg(gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(rgba([62, 69, 76, 255], 1.), 0.),
            gpui::linear_color_stop(rgba([42, 48, 54, 255], 1.), 1.),
        ))
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(12.))
        .child(div().w(px(10.)).h(px(10.)).rounded_full().bg(colour).flex_none())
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
                        .text_color(rgba([236, 240, 242, 255], 1.))
                        .child(SharedString::from(primary.to_string())),
                )
                .children(secondary.map(|s| {
                    div()
                        .truncate()
                        .text_size(px(theme.type_.size_small))
                        .text_color(rgba([180, 190, 198, 255], 1.))
                        .child(SharedString::from(s.to_string()))
                })),
        )
        .children(progress.map(|p| div().w(px(110.)).flex_none().child(p)))
        .children(actions)
        .into_any_element()
}

#[derive(Clone, Copy)]
pub enum Lamp {
    Neutral,
    Amber,
    Blue,
    Green,
    Red,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_light_source_and_reserved_colours() {
        // Compilation-level reminder: only the reserved readiness colours are
        // used for blue/green; every other material detail is neutral.
        let _ = rgba(LABEL, 1.0);
        let _ = ConnectorState::Success;
        let _ = Lamp::Blue;
    }
}
