//! In-memory `Rgba8Image` → PNG → GPUI image adapters.
//!
//! The verified ROM icon is encoded to PNG bytes in memory only. It is never
//! written to disk and never committed: it is ROM-derived user data.

use johjoh_art::Rgba8Image;

/// Encode a pixel image to PNG bytes in memory, for embedding in the authored
/// SVG or for direct GPUI display.
pub fn to_png_bytes(image: &Rgba8Image) -> Option<Vec<u8>> {
    if image.width == 0 || image.height == 0 {
        return None;
    }
    let mut bytes = Vec::new();
    image.encode_png(&mut bytes).ok()?;
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_neighbour_scaling_is_integer_and_pixel_preserving() {
        let mut source = Rgba8Image::new(2, 2);
        source.put(0, 0, [10, 20, 30, 255]);
        source.put(1, 0, [40, 50, 60, 255]);
        source.put(0, 1, [70, 80, 90, 255]);
        source.put(1, 1, [100, 110, 120, 255]);
        let scaled = source.resize_nearest(64, 64);
        assert_eq!((scaled.width, scaled.height), (64, 64));
        assert_eq!(scaled.get(0, 0), source.get(0, 0));
        assert_eq!(scaled.get(31, 0), source.get(0, 0));
        assert_eq!(scaled.get(32, 0), source.get(1, 0));
        assert_eq!(scaled.get(0, 32), source.get(0, 1));
        assert_eq!(scaled.get(63, 63), source.get(1, 1));
        assert!(to_png_bytes(&scaled)
            .unwrap()
            .starts_with(&[137, 80, 78, 71]));
    }
}
