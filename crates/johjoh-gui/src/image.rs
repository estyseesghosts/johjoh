//! In-memory `Rgba8Image` → GPUI image adapter.
//!
//! The verified ROM icon is encoded to PNG bytes in memory only. It is never
//! written to disk and never committed: it is ROM-derived user data.

use std::sync::Arc;

use gpui::{Image, ImageFormat};
use johjoh_art::Rgba8Image;

pub fn to_gpu_image(icon: &Rgba8Image) -> Option<Arc<Image>> {
    if icon.width == 0 || icon.height == 0 {
        return None;
    }
    let mut bytes = Vec::new();
    icon.encode_png(&mut bytes).ok()?;
    Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
}
