//! Johjoh's one application-owned historical material.
//!
//! This is deliberately not a Silvestris theme: the Aqua title bar, controls,
//! focus rings and inactive-window behaviour all remain Silvestris's. Only the
//! body *inside* the window is a 2009-style brushed appliance surface.
//! The texture is deterministic — no per-frame grain, no bitmap, no repeating
//! high-contrast stripes — so it vanishes perceptually when reading controls.

use gpui::{div, linear_color_stop, linear_gradient, prelude::*, px, AnyElement};
use silvestris::convert::hsla;
use silvestris::core::Rgba8;

fn grey(r: u8, g: u8, b: u8, a: f32) -> gpui::Hsla {
    let mut c = hsla(Rgba8 { r, g, b, a: 255 });
    c.a *= a;
    c
}

/// Deterministic streak positions, in logical pixels from the top of the body.
/// Only a few luminance values are used: these read as brushed metal, not as
/// a striped pattern, and do not depend on time or on the window contents.
const STREAKS: [(f32, u8, f32); 14] = [
    (9., 250, 0.030),
    (23., 60, 0.022),
    (38., 248, 0.026),
    (57., 70, 0.018),
    (74., 250, 0.024),
    (93., 65, 0.020),
    (112., 248, 0.028),
    (139., 60, 0.016),
    (164., 248, 0.022),
    (191., 70, 0.020),
    (227., 250, 0.026),
    (268., 60, 0.018),
    (312., 248, 0.022),
    (361., 70, 0.016),
];

/// The one reusable metal painter. Mount it under the whole appliance body.
pub struct BrushedMetalSurface;

impl BrushedMetalSurface {
    pub fn paint() -> AnyElement {
        let mut surface = div()
            .absolute()
            .inset(px(0.))
            .bg(linear_gradient(
                180.,
                linear_color_stop(grey(222, 225, 228, 1.), 0.),
                linear_color_stop(grey(176, 181, 186, 1.), 1.),
            ));

        // A slightly brighter upper third, then stationary hairline streaks.
        surface = surface.child(
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .right(px(0.))
                .h(px(180.))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(grey(246, 248, 250, 0.34), 0.),
                    linear_color_stop(grey(246, 248, 250, 0.), 1.),
                )),
        );
        for (y, value, alpha) in STREAKS {
            surface = surface.child(
                div()
                    .absolute()
                    .top(px(y))
                    .left(px(0.))
                    .right(px(0.))
                    .h(px(1.))
                    .bg(grey(value, value, value, alpha)),
            );
        }
        surface
            .child(
                div()
                    .absolute()
                    .top(px(0.))
                    .left(px(0.))
                    .right(px(0.))
                    .h(px(1.))
                    .bg(grey(255, 255, 255, 0.45)),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(0.))
                    .left(px(0.))
                    .right(px(0.))
                    .h(px(1.))
                    .bg(grey(40, 44, 48, 0.32)),
            )
            .into_any_element()
    }

    /// A slightly recessed plate of the same metal family. Controls feel
    /// mounted *into* the appliance rather than floating on separate cards.
    pub fn recessed_plate() -> AnyElement {
        div()
            .absolute()
            .inset(px(0.))
            .border_1()
            .border_color(grey(120, 126, 132, 0.28))
            .bg(linear_gradient(
                180.,
                linear_color_stop(grey(205, 210, 214, 1.), 0.),
                linear_color_stop(grey(170, 175, 180, 1.), 1.),
            ))
            .child(
                div()
                    .absolute()
                    .top(px(0.))
                    .left(px(1.))
                    .right(px(1.))
                    .h(px(1.))
                    .bg(grey(50, 54, 58, 0.22)),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(0.))
                    .left(px(1.))
                    .right(px(1.))
                    .h(px(1.))
                    .bg(grey(255, 255, 255, 0.34)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_material_is_stationary_and_low_contrast() {
        for i in 1..STREAKS.len() {
            assert!(STREAKS[i].0 > STREAKS[i - 1].0, "streaks must be in a fixed order");
        }
        assert!(STREAKS.iter().all(|(_, _, a)| *a <= 0.03));
        assert!(STREAKS.iter().all(|(_, v, _)| (60..=250).contains(v)));
    }
}
