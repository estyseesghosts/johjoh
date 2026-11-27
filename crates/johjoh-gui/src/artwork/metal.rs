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
/// Only nine faint rows remain: they read as aluminium at a glance and
/// effectively disappear while looking at controls. No ruled-paper striping.
const STREAKS: [(f32, u8, f32); 9] = [
    (13., 250, 0.014),
    (37., 70, 0.012),
    (64., 248, 0.015),
    (91., 65, 0.010),
    (118., 250, 0.013),
    (147., 70, 0.011),
    (183., 248, 0.014),
    (224., 60, 0.010),
    (281., 250, 0.012),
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
                linear_color_stop(grey(211, 214, 217, 1.), 0.),
                linear_color_stop(grey(177, 181, 184, 1.), 1.),
            ));

        // One weak upper glaze, then stationary hairline streaks that are
        // barely detectable when looked at directly.
        surface = surface.child(
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .right(px(0.))
                .h(px(180.))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(grey(246, 248, 250, 0.16), 0.),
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

    /// A shallow bay machined into the same chassis, not a GroupBox or a
    /// giant grey card: very low-contrast side edges, a darker top inset and
    /// a pale lower edge, with no rounded corners and no title.
    pub fn recessed_plate() -> AnyElement {
        div()
            .absolute()
            .inset(px(0.))
            .border_1()
            .border_color(grey(120, 126, 132, 0.16))
            .bg(linear_gradient(
                180.,
                linear_color_stop(grey(192, 196, 200, 1.), 0.),
                linear_color_stop(grey(168, 172, 176, 1.), 1.),
            ))
            .child(
                div()
                    .absolute()
                    .top(px(0.))
                    .left(px(1.))
                    .right(px(1.))
                    .h(px(1.))
                    .bg(grey(50, 54, 58, 0.18)),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(0.))
                    .left(px(1.))
                    .right(px(1.))
                    .h(px(1.))
                    .bg(grey(255, 255, 255, 0.26)),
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
        assert!((8..=10).contains(&STREAKS.len()));
        assert!(STREAKS.iter().all(|(_, _, a)| *a <= 0.015));
        assert!(STREAKS.iter().all(|(_, v, _)| (60..=250).contains(v)));
    }
}
