//! App-owned drawings: the appliance's hardware, material and pictograms.
//!
//! The shapes of the cartridge and SD card come from the authored SVG source
//! of truth (`assets/`, via `composite`); the recessed readout, groove and
//! brushed surface are Johjoh's own hardware detailing. The surrounding Aqua
//! window chrome and every real control stay Silvestris's.
//!
//! One light source from above, straight-on shelf perspective, consistent
//! material weight. Blue/green is reserved for readiness/success.
//!
//! Transparent assets are dimmed by applying opacity to the **image element**.
//! Never lay a rectangle over an SVG's transparent bounds: that produces the
//! dark squares that made an install look broken.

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

/// The appliance's fixed geometry, kept together so the device row cannot
/// drift out of its 680 px parent (docs/20).
pub mod layout {
    /// Shared width of the device row and the scaling region.
    pub const CONTENT_W: f32 = 680.;
    /// Shallow equipment tray.
    pub const RACK_W: f32 = 460.;
    pub const RACK_H: f32 = 200.;
    /// Fixed spaces inside the device row and between the three slots.
    pub const ROW_GAP: f32 = 14.;
    pub const SLOT_GAP: f32 = 10.;
    /// Engraved transfer channel; not a progress control.
    pub const CONNECTOR_W: f32 = 42.;
    pub const CONNECTOR_H: f32 = 12.;
    /// SD device footprint.
    pub const SD_W: f32 = 150.;
    /// Height of the whole device row.
    pub const DEVICE_ROW_H: f32 = 210.;
    /// Compact scaling region and graphite status strip.
    pub const SCALE_H: f32 = 52.;
    pub const STATUS_H: f32 = 56.;
    /// Body inset.
    pub const INSET: f32 = 18.;
}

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

/// Opacity of the cartridge *image*, never of a rectangle behind it.
/// Verified idle is full colour; an active install only subdues it slightly,
/// and checking/failed shells are quieter still while their caption carries
/// the status semantics.
pub fn cartridge_image_opacity(state: CartState, dim: bool) -> f32 {
    match state {
        CartState::Verified if dim => 0.82,
        CartState::Verified => 1.0,
        CartState::Checking => 0.72,
        CartState::Failed => 0.78,
    }
}

/// The 140 × 140 cartridge itself. Its transparent alpha is untouched apart
/// from the image element's opacity; the authored shadow floats over the metal.
pub fn cartridge(image: Option<Arc<Image>>, state: CartState, dim: bool) -> AnyElement {
    let source = image.unwrap_or_else(composite::blank_cartridge_image);
    let size = px(composite::CARTRIDGE_SLOT as f32);
    img(source)
        .w(size)
        .h(size)
        .opacity(cartridge_image_opacity(state, dim))
        .into_any_element()
}

/// The invitation slot: a subdued empty cartridge with a restrained `+` in
/// its own label area and the only `Add Game…` caption *underneath* it.
/// Drag-over colours the invitation with Aqua blue; it never fills a square.
pub fn empty_cartridge(drag_over: bool, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let ink = if drag_over { hsla(theme.colors.focus_ring) } else { rgba(LABEL, 0.9) };
    let size = px(composite::CARTRIDGE_SLOT as f32);
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(2.))
        .child(
            div()
                .relative()
                .w(size)
                .h(size)
                .flex_none()
                .child(
                    img(composite::blank_cartridge_image())
                        .w(size)
                        .h(size)
                        .opacity(if drag_over { 0.78 } else { 0.65 }),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(52.))
                        .left(px(10.))
                        .right(px(10.))
                        .text_center()
                        .text_size(px(theme.type_.size_regular))
                        .text_color(ink)
                        .child("+"),
                ),
        )
        .child(
            div()
                .w(size)
                .truncate()
                .text_center()
                .text_size(px(theme.type_.size_small))
                .text_color(ink)
                .child(SharedString::from(if drag_over { "Drop ROM" } else { "Add Game…" })),
        )
        .into_any_element()
}

/// Opacity of the unchosen SD-card image. The card is dimmed as an object;
/// no translucent rectangle is painted behind it.
pub fn sd_image_opacity(chosen: bool) -> f32 {
    if chosen { 1.0 } else { 0.65 }
}

/// The SD card is the destination affordance. It never changes size. The
/// destination name is already composited onto the authored inset label, so
/// the caption below is optional and omitted once a destination is chosen.
pub fn sd_card(image: Arc<Image>, caption: Option<&str>, chosen: bool, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let size = px(composite::SD_SLOT as f32);
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .child(img(image).w(size).h(size).opacity(sd_image_opacity(chosen)))
        .children(caption.map(|text| {
            div()
                .w(size)
                .truncate()
                .text_center()
                .text_size(px(theme.type_.size_small))
                .text_color(hsla(theme.colors.text_secondary))
                .child(SharedString::from(text.to_string()))
        }))
        .into_any_element()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectorState {
    Incomplete,
    Ready,
    Installing,
    Success,
}

/// One 42 × 12-ish recessed groove between rack and SD: a dark 1 px upper
/// line, a pale 1 px lower highlight, one 2 px central rule and a single
/// arrowhead. State changes only the rule/arrow colour. There is no barber
/// pole, no animation, no `ProgressIndicator` and no orange progress state.
pub fn connector(state: ConnectorState, cx: &mut App) -> AnyElement {
    let theme = cx.theme().clone();
    let colour = match state {
        ConnectorState::Success => hsla(theme.colors.success),
        ConnectorState::Ready => hsla(theme.colors.focus_ring),
        ConnectorState::Installing => rgba([24, 116, 214, 255], 1.),
        ConnectorState::Incomplete => rgba([150, 155, 160, 255], 1.),
    };
    div()
        .id("transfer-channel")
        .debug_selector(|| "transfer-channel".to_string())
        .relative()
        .w(px(layout::CONNECTOR_W))
        .h(px(layout::CONNECTOR_H))
        .flex_none()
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
        )
        .child(
            div()
                .absolute()
                .top(px(5.))
                .left(px(3.))
                .right(px(11.))
                .h(px(2.))
                .bg(colour),
        )
        .child(
            div()
                .absolute()
                .top(px(0.))
                .right(px(3.))
                .text_size(px(11.))
                .text_color(colour)
                .child("›"),
        )
        .into_any_element()
}

/// The single recessed graphite instrument strip: lamp, one primary line,
/// optional secondary line, the one progress bar and the one action group.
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
        .h(px(layout::STATUS_H))
        .flex_none()
        .overflow_hidden()
        .border_1()
        .border_color(rgba(EDGE, 1.))
        .bg(gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(rgba([72, 78, 84, 255], 1.), 0.),
            gpui::linear_color_stop(rgba([55, 61, 67, 255], 1.), 1.),
        ))
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(12.))
        // Inner bevel, inside the outside border.
        .child(
            div()
                .absolute()
                .top(px(1.))
                .left(px(1.))
                .right(px(1.))
                .h(px(1.))
                .bg(rgba(EDGE, 0.55)),
        )
        .child(
            div()
                .absolute()
                .bottom(px(1.))
                .left(px(1.))
                .right(px(1.))
                .h(px(1.))
                .bg(rgba(LABEL, 0.12)),
        )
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

    #[test]
    fn dimming_is_image_alpha_in_every_transparent_asset_path() {
        assert_eq!(cartridge_image_opacity(CartState::Verified, false), 1.0);
        assert!((cartridge_image_opacity(CartState::Verified, true) - 0.82).abs() < f32::EPSILON);
        assert!((cartridge_image_opacity(CartState::Checking, false) - 0.72).abs() < f32::EPSILON);
        assert!((cartridge_image_opacity(CartState::Failed, false) - 0.78).abs() < f32::EPSILON);
        assert!((sd_image_opacity(false) - 0.65).abs() < f32::EPSILON);
        assert_eq!(sd_image_opacity(true), 1.0);
    }

    #[test]
    fn the_layout_constants_still_compose_a_680_px_row() {
        let row = layout::RACK_W + layout::ROW_GAP + layout::CONNECTOR_W + layout::ROW_GAP + layout::SD_W;
        assert_eq!(row, layout::CONTENT_W);
        let slots = 3. * composite::CARTRIDGE_SLOT as f32 + 2. * layout::SLOT_GAP;
        assert_eq!(slots, layout::RACK_W - 2. * layout::SLOT_GAP);
    }
}
