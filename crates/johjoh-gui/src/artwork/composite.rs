//! Composes the authored SVG objects with user-owned content.
//!
//! A cartridge is never redrawn with `div().rounded(...)`: the dark shell,
//! clip and shading all come from `nds-cart.svg`, and only the empty
//! `game-artwork` group is filled with the verified ROM's own 32×32 icon,
//! enlarged with nearest-neighbour sampling. The SD card keeps its blue
//! plastic; the destination name is placed inside the authored inset label.
//!
//! Each composite is keyed by the verified row id, so three games can be
//! loaded at once with three different labels and a replaced ROM cannot keep
//! the old game's art. The rasterized GPUI image and its SVG bytes are cached
//! per row.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use base64::Engine;
use gpui::{Image, ImageFormat};
use johjoh_art::Rgba8Image;

use super::assets::{GAME_ART_ANCHOR, NDS_CART_SVG, SD_CARD_SVG, SD_LABEL_ANCHOR};
use crate::image;

/// Logical slot sizes, matching the locked appliance geometry (docs/20).
/// Three 140 px cartridges plus two 10 px gaps leave 10 px margins in the
/// 460 px tray; `slot_sized()` rasterizes each SVG at its exact display size.
pub const CARTRIDGE_SLOT: u32 = 140;
pub const SD_SLOT: u32 = 150;

fn escape_xml(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Give the derived SVG the exact intrinsic size of its slot so GPUI
/// rasterizes it once at the size it will be shown, rather than scaling a
/// 512 px bitmap down with a filtering sampler.
pub(crate) fn slot_sized(svg: &str, size: u32) -> String {
    svg.replacen(
        "width=\"512\" height=\"512\"",
        &format!("width=\"{size}\" height=\"{size}\""),
        1,
    )
}

/// Inject an integer-scaled, nearest-neighbour DS icon into the authored clip.
/// `preserveAspectRatio="meet"` keeps the whole square icon; the clip path and
/// shading in the SVG do the masking. `pixelated` makes resvg choose nearest
/// sampling, so the result keeps hard pixel edges.
pub fn cartridge_svg(icon_png: &[u8]) -> Option<Vec<u8>> {
    if !NDS_CART_SVG.contains(GAME_ART_ANCHOR) {
        return None;
    }
    let data = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(icon_png)
    );
    let replacement = format!(
        r#"<g id="game-artwork" clip-path="url(#game-label-clip)"><image x="45.57" y="86.8" width="286.53" height="256.35" preserveAspectRatio="xMidYMid meet" image-rendering="pixelated" style="image-rendering:pixelated" href="{data}"/></g>"#
    );
    let composed = NDS_CART_SVG.replacen(GAME_ART_ANCHOR, &replacement, 1);
    Some(slot_sized(&composed, CARTRIDGE_SLOT).into_bytes())
}

/// Usable width of the authored inset label, in SVG user units (the label is
/// about 145 units wide; leave a little clearance on each side).
pub const SD_LABEL_BUDGET: f32 = 128.0;
const SD_LABEL_FONT: f32 = 15.0;

fn char_width(c: char) -> f32 {
    match c {
        'i' | 'l' | 'j' | '.' | ',' | ':' | ';' | '\'' | ' ' => 0.32,
        'm' | 'w' | 'M' | 'W' => 0.90,
        c if c.is_uppercase() || c.is_ascii_digit() => 0.68,
        c if !c.is_ascii() => 0.95,
        _ => 0.55,
    }
}

/// Conservative width estimate in SVG user units. Short names are returned
/// unchanged; long ones get a deliberate middle ellipsis so recognisable
/// beginning and ending portions survive. The clip path is never used to
/// truncate by accident.
pub fn fit_sd_label(name: &str, budget: f32) -> String {
    let width = |s: &str| s.chars().map(char_width).sum::<f32>() * SD_LABEL_FONT;
    if width(name) <= budget {
        return name.to_string();
    }
    let half = (budget - width("…")) / 2.0;
    let chars: Vec<char> = name.chars().collect();
    let mut left = String::new();
    let mut left_units = 0.0;
    for c in &chars {
        let units = char_width(*c) * SD_LABEL_FONT;
        if left_units + units > half {
            break;
        }
        left_units += units;
        left.push(*c);
    }
    let mut right = String::new();
    let mut right_units = 0.0;
    for c in chars.iter().rev() {
        let units = char_width(*c) * SD_LABEL_FONT;
        if right_units + units > half {
            break;
        }
        right_units += units;
        right.insert(0, *c);
    }
    let fitted = format!("{left}…{right}");
    if left.is_empty() || right.is_empty() {
        // Extreme narrow budgets: keep the ellipsis and the most legible end.
        return format!("…{}", chars.last().unwrap());
    }
    fitted
}

/// Put the fitted final path component on the SD card's inset blue label.
/// The full display path belongs in the tooltip and Log, never below the card.
pub fn sd_card_svg(name: &str) -> Option<Vec<u8>> {
    if !SD_CARD_SVG.contains(SD_LABEL_ANCHOR) {
        return None;
    }
    let fitted = fit_sd_label(name, SD_LABEL_BUDGET);
    let text = format!(
        "<text id=\"destination-name\" x=\"202.2\" y=\"148\" text-anchor=\"middle\" font-family=\"Lato, sans-serif\" font-size=\"15\" font-weight=\"bold\" fill=\"#123a63\">{}</text>\n    {}",
        escape_xml(&fitted),
        SD_LABEL_ANCHOR
    );
    let composed = SD_CARD_SVG.replacen(SD_LABEL_ANCHOR, &text, 1);
    Some(slot_sized(&composed, SD_SLOT).into_bytes())
}

fn svg_image(bytes: Vec<u8>) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, bytes))
}

/// The authored shell with its empty label, for the add/checking/failed
/// slots. It is one shared GPUI image, rasterized at the exact slot size.
pub fn blank_cartridge_image() -> Arc<Image> {
    static BLANK: OnceLock<Arc<Image>> = OnceLock::new();
    BLANK
        .get_or_init(|| svg_image(slot_sized(NDS_CART_SVG, CARTRIDGE_SLOT).into_bytes()))
        .clone()
}

/// Three independent cartridge composites, cached by verified row identity.
#[derive(Default)]
pub struct CartridgeComposite {
    images: HashMap<u64, Arc<Image>>,
}

impl CartridgeComposite {
    pub fn new() -> Self {
        Self::default()
    }

    /// Build (once) the composite for a row. The 32×32 banner icon is enlarged
    /// to exactly 64×64 by nearest-neighbour sampling before embedding.
    pub fn compose(&mut self, id: u64, icon: &Rgba8Image) -> Option<Arc<Image>> {
        if let Some(image) = self.images.get(&id) {
            return Some(image.clone());
        }
        let enlarged = icon.resize_nearest(64, 64);
        let png = image::to_png_bytes(&enlarged)?;
        let svg = cartridge_svg(&png)?;
        let image = svg_image(svg);
        self.images.insert(id, image.clone());
        Some(image)
    }

    pub fn image(&self, id: u64) -> Option<Arc<Image>> {
        self.images.get(&id).cloned()
    }

    /// Called when a row is removed or replaced by a newly verified ROM, so
    /// stale art can never survive a same-game replacement.
    pub fn invalidate(&mut self, id: u64) {
        self.images.remove(&id);
    }

    pub fn retain(&mut self, live: &[u64]) {
        self.images.retain(|id, _| live.contains(id));
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.images.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon() -> Rgba8Image {
        let mut image = Rgba8Image::new(32, 32);
        image.put(0, 0, [240, 40, 20, 255]);
        image.put(31, 31, [20, 40, 240, 255]);
        image
    }

    #[test]
    fn a_composite_embeds_the_verified_icon_in_the_authored_clip() {
        let bytes = cartridge_svg(&image::to_png_bytes(&icon()).unwrap()).unwrap();
        let svg = String::from_utf8(bytes).unwrap();
        assert!(svg.contains("id=\"game-artwork\""));
        assert!(svg.contains("clip-path=\"url(#game-label-clip)\""));
        assert!(svg.contains("href=\"data:image/png;base64,"));
        assert!(svg.contains("image-rendering:pixelated"));
        assert!(svg.contains("width=\"140\" height=\"140\""));
        assert!(!svg.contains("width=\"512\" height=\"512\""));
    }

    #[test]
    fn three_rows_get_three_cached_composites_and_replacement_invalidates_one() {
        let mut cache = CartridgeComposite::new();
        for id in 1..=3 {
            assert!(cache.compose(id, &icon()).is_some());
        }
        assert_eq!(cache.len(), 3);
        let before = cache.image(2).unwrap().id();
        assert_eq!(
            cache.compose(2, &icon()).unwrap().id(),
            before,
            "a cache hit must not rebuild"
        );

        cache.invalidate(2);
        assert!(cache.image(2).is_none());
        assert_eq!(cache.len(), 2);
        cache.compose(2, &icon());
        cache.retain(&[1, 3]);
        assert_eq!(cache.len(), 2);
        assert!(cache.image(2).is_none());
    }

    #[test]
    fn destination_text_is_xml_escaped_and_placed_on_the_label() {
        let svg = String::from_utf8(sd_card_svg("A&B <Games>").unwrap()).unwrap();
        assert!(svg.contains("A&amp;B &lt;Games&gt;"));
        assert!(svg.contains("id=\"destination-name\""));
        assert!(svg.contains("clip-path=\"url(#label-clip)\""));
        assert!(svg.contains("width=\"150\" height=\"150\""));
        assert!(!svg.contains("A&B <Games>"));
    }

    #[test]
    fn destination_labels_are_fitted_not_clipped() {
        assert_eq!(fit_sd_label("johjoh-test", SD_LABEL_BUDGET), "johjoh-test");
        let long = "a-very-long-destination-name-that-would-never-fit";
        let fitted = fit_sd_label(long, SD_LABEL_BUDGET);
        assert!(fitted.contains('…'));
        assert!(
            fitted.starts_with("a-very") && fitted.ends_with("fit"),
            "{fitted}"
        );
        assert!(fitted.chars().count() < long.chars().count());
        let unicode = fit_sd_label("Pokémon-セーブ-データ-長い名前", SD_LABEL_BUDGET);
        assert!(unicode.contains('…'));
        let windows_component =
            fit_sd_label("long-windows-folder-name with spaces", SD_LABEL_BUDGET);
        assert!(windows_component.contains('…'));
        assert_eq!(fit_sd_label("A&B <Games>", SD_LABEL_BUDGET), "A&B <Games>");
    }
}
