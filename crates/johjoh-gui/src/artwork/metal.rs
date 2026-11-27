//! Johjoh's one application-owned material.
//!
//! Silvestris still paints the native title/toolbar band; Johjoh supplies the
//! body surface below it and a narrowly scoped wrapper inside the toolbar.
//! Both use the same deterministic grain function and the same boundary colour
//! derived from the active/inactive Silvestris chrome token. This is a local
//! visual workaround, not a shared texture behind the native band (the limit
//! is recorded in docs/SILVESTRIS-UPGRADE-TICKET.MD).

use gpui::{
    canvas, div, linear_color_stop, linear_gradient, prelude::*, px, size, AnyElement, App, Window,
};
use silvestris::convert::{hairline, hsla};
use silvestris::core::Rgba8;
use silvestris::ActiveTheme;

fn grey(r: u8, g: u8, b: u8, a: f32) -> gpui::Hsla {
    let mut c = hsla(Rgba8 { r, g, b, a: 255 });
    c.a *= a;
    c
}

/// Deterministic, low-contrast grain: no random noise, no repeating rules.
/// The hash keeps neighbouring rows different without a visible pattern.
pub fn grain_alpha(row: usize) -> f32 {
    let mixed = (row.wrapping_mul(1103515245).wrapping_add(12345)) >> 16;
    let jitter = (mixed & 0x3ff) as f32 / 1023.0;
    0.016 + jitter * 0.022
}

/// Whether a grain row is a dark recess or a pale catch-light.
fn grain_is_light(row: usize) -> bool {
    (row.wrapping_mul(2654435761) >> 24) & 1 == 1
}

fn paint_grain(window: &mut Window, bounds: gpui::Bounds<gpui::Pixels>, strength: f32) {
    let step = (2.0 * hairline(window).as_f32()).max(1.0);
    let thickness = hairline(window);
    let mut y = bounds.origin.y;
    let mut row = 0usize;
    while y < bounds.bottom() {
        let alpha = grain_alpha(row) * strength;
        let colour = if grain_is_light(row) {
            grey(255, 255, 255, alpha)
        } else {
            grey(74, 80, 86, alpha)
        };
        window.paint_quad(gpui::fill(
            gpui::Bounds::new(
                gpui::point(bounds.origin.x, y),
                size(bounds.size.width, thickness),
            ),
            colour,
        ));
        y += gpui::px(step);
        row += 1;
    }
}

/// The colour where Silvestris's toolbar band finishes. Taken from the theme
/// so an inactive window does not keep the active boundary colour.
fn boundary(window: &Window, cx: &App) -> gpui::Hsla {
    let theme = cx.theme();
    let chrome = if window.is_window_active() {
        theme.chrome.active
    } else {
        theme.chrome.inactive
    };
    hsla(chrome.fill.to)
}

pub struct BrushedMetalSurface;

impl BrushedMetalSurface {
    /// The one opaque body surface, mounted by `app.rs` beneath the page.
    /// It begins at the toolbar boundary colour and eases into the aluminium
    /// ramp without adding a second top rule or a broad white glaze.
    pub fn body(window: &Window, cx: &App) -> AnyElement {
        div()
            .absolute()
            .inset(px(0.))
            .bg(linear_gradient(
                180.,
                linear_color_stop(boundary(window, cx), 0.),
                linear_color_stop(grey(183, 187, 190, 1.), 1.),
            ))
            .child(div().absolute().inset(px(0.)).bg(linear_gradient(
                180.,
                linear_color_stop(grey(211, 214, 216, 0.72), 0.),
                linear_color_stop(grey(200, 204, 206, 0.), 0.78),
            )))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| paint_grain(window, bounds, 1.0),
                )
                .absolute()
                .size_full(),
            )
            .into_any_element()
    }

    /// Transparent grain painted over the native toolbar band, beneath the
    /// toolbar controls. It never draws a background or intercepts pointer
    /// events (canvas has no interactivity).
    pub fn toolbar_grain() -> AnyElement {
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| paint_grain(window, bounds, 0.55),
        )
        .absolute()
        .size_full()
        .into_any_element()
    }

    /// Covers exactly one device pixel of Silvestris's dark separator with
    /// the same colour the body starts from. Device-scale aware via `hairline`.
    pub fn separator_cover(window: &Window, cx: &App) -> AnyElement {
        let colour = boundary(window, cx);
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(0.))
            .h(hairline(window))
            .bg(colour)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grain_is_stationary_dense_and_barely_visible() {
        for row in 0..512 {
            let a = grain_alpha(row);
            assert!((0.016..0.039).contains(&a));
            assert_eq!(
                a,
                grain_alpha(row),
                "grain must not depend on time or frame"
            );
        }
        let first: Vec<f32> = (0..48).map(grain_alpha).collect();
        assert!(
            first.windows(2).any(|w| w[0] != w[1]),
            "grain must have fine irregularity"
        );
    }
}
