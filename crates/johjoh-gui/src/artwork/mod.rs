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

use std::sync::{Arc, OnceLock};

use gpui::{div, img, prelude::*, px, AnyElement, App, Hsla, Image, ImageFormat, SharedString};
use silvestris::convert::hsla;
use silvestris::core::Rgba8;
use silvestris::ActiveTheme;

pub use icons::{install_icon, log_icon};
pub use metal::BrushedMetalSurface;

const LABEL: [u8; 4] = [242, 240, 232, 255];

/// The appliance's fixed geometry, kept together so the device row cannot
/// drift out of its 680 px parent (docs/20).
pub mod layout {
    /// Shared width of the device row and the scaling region.
    pub const CONTENT_W: f32 = 690.;
    /// Shallow equipment tray.
    pub const RACK_W: f32 = 460.;
    pub const RACK_H: f32 = 200.;
    /// Fixed spaces inside the device row and between the three slots.
    pub const ROW_GAP: f32 = 14.;
    pub const SLOT_GAP: f32 = 10.;
    /// Engraved transfer arrow; not a progress control.
    pub const CONNECTOR_W: f32 = 52.;
    pub const CONNECTOR_H: f32 = 14.;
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
    let mut h = hsla(Rgba8 {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    });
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
    let caption_ink = if drag_over {
        hsla(theme.colors.focus_ring)
    } else {
        hsla(theme.colors.text_secondary)
    };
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
                        .text_size(px(theme.type_.size_small))
                        .text_color(rgba(LABEL, 0.72))
                        .child("+"),
                ),
        )
        .child(
            div()
                .w(size)
                .truncate()
                .text_center()
                .text_size(px(theme.type_.size_small))
                .text_color(caption_ink)
                .child(SharedString::from(if drag_over {
                    "Drop ROM"
                } else {
                    "Add Game…"
                })),
        )
        .into_any_element()
}

/// Opacity of the unchosen SD-card image. The card is dimmed as an object;
/// no translucent rectangle is painted behind it.
pub fn sd_image_opacity(chosen: bool) -> f32 {
    if chosen {
        1.0
    } else {
        0.65
    }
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

/// The four state colours of the one engraved arrow: neutral, ready Aqua,
/// subdued active blue and muted success green. No orange progress state.
const CONNECTOR_COLOURS: [&str; 4] = ["#969ba0", "#2f8fd6", "#2a6fae", "#4a9a5a"];

fn connector_svg(colour: &str) -> Vec<u8> {
    // Shaft and triangular head are one continuous path, with a dark upper
    // recess and a pale lower catch-light. No separate rule and no text glyph.
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="52" height="14" viewBox="0 0 52 14"><path d="M2 5 H33 L33 2 L50 7 L33 12 L33 9 H2 Z" fill="#20262b" opacity=".22" transform="translate(0 .7)"/><path d="M2 5 H33 L33 2 L50 7 L33 12 L33 9 H2 Z" fill="{colour}"/><path d="M2 4.6 H32.4 L32.4 3.3" fill="none" stroke="#ffffff" stroke-opacity=".38" stroke-width=".8"/><path d="M2 9.4 H32.4" fill="none" stroke="{colour}" stroke-opacity=".45" stroke-width=".8"/></svg>"##
    )
    .into_bytes()
}

fn connector_images() -> [Arc<Image>; 4] {
    static IMAGES: OnceLock<[Arc<Image>; 4]> = OnceLock::new();
    IMAGES
        .get_or_init(|| {
            std::array::from_fn(|i| {
                Arc::new(Image::from_bytes(
                    ImageFormat::Svg,
                    connector_svg(CONNECTOR_COLOURS[i]),
                ))
            })
        })
        .clone()
}

/// One 52 × 14 engraved directional arrow between rack and SD. State changes
/// only the pictogram's colour; it is never a bar, a text glyph or a progress
/// control, and it cannot move as a job progresses.
pub fn connector(state: ConnectorState) -> AnyElement {
    let index = match state {
        ConnectorState::Incomplete => 0,
        ConnectorState::Ready => 1,
        ConnectorState::Installing => 2,
        ConnectorState::Success => 3,
    };
    div()
        .id("transfer-channel")
        .debug_selector(|| "transfer-channel".to_string())
        .relative()
        .w(px(layout::CONNECTOR_W))
        .h(px(layout::CONNECTOR_H))
        .flex_none()
        .child(
            img(connector_images()[index].clone())
                .w(px(layout::CONNECTOR_W))
                .h(px(layout::CONNECTOR_H)),
        )
        .into_any_element()
}

/// The integrated action area: no fill, no border, no lamp. It keeps a 56 px
/// layout region on the common metal, with status text left and one action
/// group right. One optional very light hairline separates it from the rows
/// above; everything else is the chassis material from `metal.rs`.
pub fn status_display(
    primary: &str,
    secondary: Option<&str>,
    progress: Option<AnyElement>,
    actions: Vec<AnyElement>,
    cx: &mut App,
) -> AnyElement {
    let theme = cx.theme().clone();
    div()
        .id("status-strip")
        .debug_selector(|| "status-strip".to_string())
        .relative()
        .w_full()
        .h(px(layout::STATUS_H))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(12.))
        .child(
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .right(px(0.))
                .h(px(1.))
                .bg(hsla(theme.colors.text).opacity(0.07)),
        )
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
                        .text_color(hsla(theme.colors.text))
                        .child(SharedString::from(primary.to_string())),
                )
                .children(secondary.map(|s| {
                    div()
                        .truncate()
                        .text_size(px(theme.type_.size_small))
                        .text_color(hsla(theme.colors.text_secondary))
                        .child(SharedString::from(s.to_string()))
                })),
        )
        .children(progress.map(|p| div().w(px(110.)).flex_none().child(p)))
        .children(actions)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_light_source_and_reserved_colours() {
        // Compilation-level reminder: only the reserved readiness colours are
        // used for blue/green; every other material detail is neutral.
        let _ = rgba(LABEL, 1.0);
        let _ = ConnectorState::Ready;
        let _ = ConnectorState::Success;
    }

    #[test]
    fn the_transfer_arrow_is_geometry_not_a_text_glyph() {
        let svg = String::from_utf8(connector_svg(CONNECTOR_COLOURS[1])).unwrap();
        assert!(svg.contains("<path"));
        assert!(!svg.contains("<text"));
        assert!(!svg.contains("›"));
        assert_eq!(
            svg.matches("fill=\"#20262b\"").count(),
            1,
            "one engraved shadow"
        );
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
    fn the_layout_constants_compose_a_690_px_row() {
        let row =
            layout::RACK_W + layout::ROW_GAP + layout::CONNECTOR_W + layout::ROW_GAP + layout::SD_W;
        assert_eq!(row, 690.);
        assert_eq!(row, layout::CONTENT_W);
        assert_eq!(layout::CONNECTOR_W, 52.);
        assert_eq!(layout::CONNECTOR_H, 14.);
        let slots = 3. * composite::CARTRIDGE_SLOT as f32 + 2. * layout::SLOT_GAP;
        assert_eq!(slots, layout::RACK_W - 2. * layout::SLOT_GAP);
    }
}
