//! Two deliberately full-colour, skeuomorphic 32×32 toolbar pictograms.
//!
//! These are small derivative compositions from the same visual language as
//! the central cartridge/SD assets, redrawn for the toolbar slot — not a
//! shrunken 512 px SVG whose label would be unreadable. Silvestris supplies
//! the pressed/selected/inactive state bits; it does not recolour consumer
//! artwork, so the alpha is applied here.

use std::sync::Arc;

use gpui::{div, img, prelude::*, px, AnyElement, App, Image, ImageFormat, Window};
use silvestris::icons::PictorialState;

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

fn install_svg(a: f32) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#5c6066"/><stop offset="1" stop-color="#24272b"/></linearGradient><linearGradient id="b" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#3a5390"/><stop offset="1" stop-color="#16264c"/></linearGradient></defs><g opacity="{a}"><path d="M1.5 4.5h17v23h-17z" fill="url(#s)" stroke="#0d0f11" stroke-width="1.2"/><rect x="4" y="9" width="12" height="11" rx="1" fill="#f2f0e8"/><rect x="6.5" y="11" width="7" height="7" fill="#d8654d"/><path d="M2 5.7h16" stroke="#e3e5e8" stroke-opacity=".5"/><path d="M20 8.5h10v15H20z" fill="url(#b)" stroke="#0a1732" stroke-width="1"/><rect x="22" y="11" width="6" height="8" rx="1" fill="#dceefb"/><path d="M22 12.5h6" stroke="#59bcae" stroke-width="1.2"/><rect x="22" y="9.6" width="3" height="1" fill="#b8c2d2"/></g></svg>"##
    )
}

fn log_svg(a: f32) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><g opacity="{a}"><path d="M7 2.5h14l4 4v23H7z" fill="#f4f2ea" stroke="#3b3f44" stroke-width="1.2"/><path d="M21 2.5v4h4" fill="#cfd1d0" stroke="#3b3f44" stroke-width="1"/><path d="M10 11h12M10 15h12M10 19h9M10 23h11" stroke="#53585e" stroke-width="1"/><circle cx="23.5" cy="24.5" r="2.3" fill="#2f74ba" stroke="#12345c" stroke-width=".7"/><path d="M8 4.5h11" stroke="#fff" stroke-opacity=".65"/></g></svg>"##
    )
}

fn render(svg: String) -> AnyElement {
    let image = Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()));
    div().w(px(32.)).h(px(32.)).flex_none().child(img(image)).into_any_element()
}

/// Pictorial `Install`: dark cartridge at left, blue SD at right, minimal
/// overlap, matched visual weight to the Log sheet.
pub fn install_icon(state: PictorialState, _window: &mut Window, cx: &mut App) -> impl IntoElement {
    let _ = cx;
    render(install_svg(alpha(state)))
}

/// Pictorial `Log`: a small paper log with restrained lines and one blue mark.
pub fn log_icon(state: PictorialState, _window: &mut Window, cx: &mut App) -> impl IntoElement {
    let _ = cx;
    render(log_svg(alpha(state)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictograms_are_redrawn_at_their_slot_size_with_state_alpha() {
        let normal = install_svg(1.0);
        let inactive = install_svg(0.34);
        assert!(normal.contains("width=\"32\" height=\"32\""));
        assert!(normal.contains("opacity=\"1\""));
        assert!(inactive.contains("opacity=\"0.34\""));
        assert!(log_svg(1.0).contains("<circle"));
        assert!(alpha(PictorialState::normal()) == 1.0);
        assert!(alpha(PictorialState::disabled()) < 0.5);
        assert!(alpha(PictorialState::inactive()) < 0.5);
    }
}
