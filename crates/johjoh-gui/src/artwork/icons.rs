//! The two pictorial toolbar modes use the requested artwork verbatim.
//!
//! Install is the canonical unbranded cartridge SVG rendered straight into
//! the 32 × 32 slot; Log is `docs/console.png` embedded as supplied. Both are
//! cached once. Silvestris supplies selected/pressed/inactive chrome, so the
//! only state work here is dimming the artwork as a whole — never a square
//! painted behind a transparent pictogram.

use std::sync::{Arc, OnceLock};

use gpui::{div, img, prelude::*, px, AnyElement, App, Image, ImageFormat, ObjectFit, Window};
use silvestris::icons::PictorialState;

use super::assets::{CONSOLE_PNG, NDS_CART_SVG};
use super::composite::slot_sized;

fn alpha(state: PictorialState) -> f32 {
    if !state.enabled {
        0.42
    } else if !state.active_window {
        0.34
    } else if state.pressed {
        0.82
    } else {
        1.0
    }
}

fn install_image() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE
        .get_or_init(|| {
            Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                slot_sized(NDS_CART_SVG, 32).into_bytes(),
            ))
        })
        .clone()
}

fn log_image() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE
        .get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Png, CONSOLE_PNG.to_vec())))
        .clone()
}

fn render(image: Arc<Image>, state: PictorialState) -> AnyElement {
    div()
        .w(px(32.))
        .h(px(32.))
        .flex_none()
        .child(
            img(image)
                .w(px(32.))
                .h(px(32.))
                .object_fit(ObjectFit::Contain)
                .opacity(alpha(state)),
        )
        .into_any_element()
}

/// Pictorial `Install`: the authored blank cartridge, never a redrawn
/// miniature and never the currently loaded game's artwork.
pub fn install_icon(state: PictorialState, _window: &mut Window, cx: &mut App) -> impl IntoElement {
    let _ = cx;
    render(install_image(), state)
}

/// Pictorial `Log`: the supplied CRT/console artwork at its native aspect.
pub fn log_icon(state: PictorialState, _window: &mut Window, cx: &mut App) -> impl IntoElement {
    let _ = cx;
    render(log_image(), state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictograms_use_the_requested_artwork_and_state_alpha() {
        let cart = String::from_utf8(slot_sized(NDS_CART_SVG, 32).into_bytes()).unwrap();
        assert!(cart.contains("width=\"32\" height=\"32\""));
        assert!(!cart.contains("data:image/png;base64"));
        assert!(CONSOLE_PNG.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        assert_eq!(alpha(PictorialState::normal()), 1.0);
        assert!(alpha(PictorialState::disabled()) < 0.5);
        assert!(alpha(PictorialState::inactive()) < 0.5);
    }

    #[test]
    fn no_hand_authored_toolbar_pictogram_remains() {
        let source = include_str!("icons.rs");
        let markup = ["<", "svg"].concat();
        let gradient = ["linear", "Gradient"].concat();
        assert!(
            !source.contains(&markup),
            "pictograms come from the canonical assets"
        );
        assert!(!source.contains(&gradient), "no hand-drawn substitutes");
    }
}
