//! The two authored SVG objects are the canonical source of truth for the
//! appliance's hardware. They are embedded in the executable, so a release
//! never depends on loose files beside it, and they keep their transparent
//! backgrounds.
//!
//! Do not run an SVG optimiser over these files: it may rename or collapse the
//! empty composition hooks that the cartridge compositor fills at runtime.
//! The tests below fail loudly if an authored hook is lost.

/// Unbranded dark NDS-style cartridge with an empty, clipped `game-artwork`
/// group. Copied verbatim from `docs/ds-cartridge.svg`.
pub const NDS_CART_SVG: &str = include_str!("../../assets/appliance/nds-cart.svg");
/// Unbranded blue full-size SD card with an inset label. Copied verbatim from
/// `docs/sd-card-revised.svg`.
pub const SD_CARD_SVG: &str = include_str!("../../assets/appliance/sd-card.svg");
/// The supplied Log pictogram, embedded verbatim from `docs/console.png`.
/// It stays square and keeps its transparent background in the 32 × 32 slot.
pub const CONSOLE_PNG: &[u8] = include_bytes!("../../../../docs/console.png");

/// The exact self-closing group in `NDS_CART_SVG` that receives injected art.
/// Authored art bounds: x=45.57 y=86.8 width=286.53 height=256.35.
pub const GAME_ART_ANCHOR: &str = r#"<g id="game-artwork" clip-path="url(#game-label-clip)"/>"#;

/// The group in `SD_CARD_SVG` whose clip matches the inset label; the
/// destination name is inserted here so it sits on the blue paper, not on the
/// plastic shell.
pub const SD_LABEL_ANCHOR: &str =
    r##"<use xlink:href="#label" fill="none" stroke="url(#label-edge)" stroke-width=".85"/>"##;

#[cfg(test)]
mod tests {
    use super::*;

    fn count(haystack: &str, needle: &str) -> usize {
        haystack.matches(needle).count()
    }

    #[test]
    fn cartridge_keeps_its_authored_composition_hooks() {
        assert_eq!(count(NDS_CART_SVG, r#"id="game-artwork""#), 1);
        assert_eq!(count(NDS_CART_SVG, r#"id="game-label-clip""#), 1);
        assert_eq!(count(NDS_CART_SVG, GAME_ART_ANCHOR), 1);
        assert!(NDS_CART_SVG.contains("Artwork bounds: x=45.57 y=86.8 width=286.53 height=256.35"));
        assert!(
            !NDS_CART_SVG.contains("data:image/png;base64"),
            "the source must stay un-composited"
        );
    }

    #[test]
    fn sd_card_keeps_its_inset_label_hook() {
        assert_eq!(count(SD_CARD_SVG, r#"id="label-decoration""#), 1);
        assert_eq!(count(SD_CARD_SVG, SD_LABEL_ANCHOR), 1);
        assert_eq!(
            count(SD_CARD_SVG, "<text"),
            0,
            "the source must not contain a baked-in label"
        );
    }

    #[test]
    fn the_supplied_console_artwork_is_a_square_png() {
        assert!(CONSOLE_PNG.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        let width = u32::from_be_bytes(CONSOLE_PNG[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(CONSOLE_PNG[20..24].try_into().unwrap());
        assert_eq!(
            width, height,
            "the toolbar must not distort the console art"
        );
    }

    #[test]
    fn assets_have_no_baked_in_background_or_branding() {
        for svg in [NDS_CART_SVG, SD_CARD_SVG] {
            assert!(svg.contains("<svg "));
            assert!(!svg.contains("<text"));
            assert!(!svg.to_ascii_lowercase().contains("nintendo"));
        }
    }
}
