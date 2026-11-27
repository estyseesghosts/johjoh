//! A minimal straight-alpha RGBA8 image with PNG I/O and the pixel-exact
//! operations the packager needs. No resampling filters that blur pixel art.

use std::io::{Read, Write};

use crate::ArtError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Rgba8Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Largest PNG we decode (project art and override images are small).
const MAX_PIXELS: u64 = 4096 * 4096;

impl Rgba8Image {
    pub fn new(width: u32, height: u32) -> Self {
        Rgba8Image { width, height, pixels: vec![0; width as usize * height as usize * 4] }
    }

    pub fn filled(width: u32, height: u32, rgba: [u8; 4]) -> Self {
        let mut img = Self::new(width, height);
        for px in img.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&rgba);
        }
        img
    }

    pub fn get(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        self.pixels[i..i + 4].try_into().unwrap()
    }

    pub fn put(&mut self, x: u32, y: u32, rgba: [u8; 4]) {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        self.pixels[i..i + 4].copy_from_slice(&rgba);
    }

    /// Nearest-neighbour resample (pixel-preserving; no blur).
    pub fn resize_nearest(&self, w: u32, h: u32) -> Rgba8Image {
        let mut out = Rgba8Image::new(w, h);
        for y in 0..h {
            let sy = (y as u64 * self.height as u64 / h as u64) as u32;
            for x in 0..w {
                let sx = (x as u64 * self.width as u64 / w as u64) as u32;
                out.put(x, y, self.get(sx, sy));
            }
        }
        out
    }

    /// Composite over an opaque colour (straight alpha, integer rounding).
    pub fn flatten_over(&self, bg: [u8; 3]) -> Rgba8Image {
        let mut out = self.clone();
        for px in out.pixels.chunks_exact_mut(4) {
            let a = px[3] as u32;
            for c in 0..3 {
                px[c] = ((px[c] as u32 * a + bg[c] as u32 * (255 - a) + 127) / 255) as u8;
            }
            px[3] = 255;
        }
        out
    }

    pub fn decode_png<R: Read>(r: R) -> Result<Rgba8Image, ArtError> {
        let mut dec = png::Decoder::new(r);
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = dec.read_info().map_err(|e| ArtError::Image(e.to_string()))?;
        let info = reader.info();
        if info.width as u64 * info.height as u64 > MAX_PIXELS {
            return Err(ArtError::Image("the image is too large".into()));
        }
        let mut buf = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut buf).map_err(|e| ArtError::Image(e.to_string()))?;
        let (w, h) = (frame.width, frame.height);
        let src = &buf[..frame.buffer_size()];
        let mut img = Rgba8Image::new(w, h);
        let n = (w * h) as usize;
        match frame.color_type {
            png::ColorType::Rgba => img.pixels.copy_from_slice(&src[..n * 4]),
            png::ColorType::Rgb => {
                for i in 0..n {
                    img.pixels[i * 4..i * 4 + 3].copy_from_slice(&src[i * 3..i * 3 + 3]);
                    img.pixels[i * 4 + 3] = 255;
                }
            }
            png::ColorType::GrayscaleAlpha => {
                for i in 0..n {
                    let (g, a) = (src[i * 2], src[i * 2 + 1]);
                    img.pixels[i * 4..i * 4 + 4].copy_from_slice(&[g, g, g, a]);
                }
            }
            png::ColorType::Grayscale => {
                for i in 0..n {
                    let g = src[i];
                    img.pixels[i * 4..i * 4 + 4].copy_from_slice(&[g, g, g, 255]);
                }
            }
            png::ColorType::Indexed => return Err(ArtError::Image("unexpanded indexed PNG".into())),
        }
        Ok(img)
    }

    pub fn load_png(path: &std::path::Path) -> Result<Rgba8Image, ArtError> {
        Self::decode_png(std::io::BufReader::new(std::fs::File::open(path)?))
    }

    pub fn encode_png<W: Write>(&self, w: W) -> Result<(), ArtError> {
        let mut enc = png::Encoder::new(w, self.width, self.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| ArtError::Image(e.to_string()))?;
        writer.write_image_data(&self.pixels).map_err(|e| ArtError::Image(e.to_string()))?;
        writer.finish().map_err(|e| ArtError::Image(e.to_string()))
    }

    pub fn save_png(&self, path: &std::path::Path) -> Result<(), ArtError> {
        let f = std::io::BufWriter::new(std::fs::File::create(path)?);
        self.encode_png(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The GUI scales the DS banner icon by an exact factor of two. Every
    /// source pixel must become a 2x2 block with no filtering at any edge.
    #[test]
    fn synthetic_32x32_icon_scales_to_exact_2x2_blocks() {
        let mut src = Rgba8Image::new(32, 32);
        for y in 0..32u32 {
            for x in 0..32u32 {
                src.put(x, y, [(x * 7) as u8, (y * 11) as u8, (x ^ y) as u8, 255]);
            }
        }
        let big = src.resize_nearest(64, 64);
        assert_eq!((big.width, big.height), (64, 64));
        for y in 0..64u32 {
            for x in 0..64u32 {
                assert_eq!(big.get(x, y), src.get(x / 2, y / 2), "at ({x},{y})");
            }
        }
        // Edges must not be blended with a neighbour or with transparency.
        assert_eq!(big.get(0, 0), src.get(0, 0));
        assert_eq!(big.get(63, 63), src.get(31, 31));
    }

    #[test]
    fn png_roundtrip_and_nearest() {
        let mut img = Rgba8Image::new(2, 2);
        img.put(0, 0, [255, 0, 0, 255]);
        img.put(1, 1, [0, 0, 255, 128]);
        let mut buf = Vec::new();
        img.encode_png(&mut buf).unwrap();
        assert_eq!(Rgba8Image::decode_png(&buf[..]).unwrap(), img);
        let big = img.resize_nearest(4, 4);
        assert_eq!(big.get(1, 1), [255, 0, 0, 255]);
        assert_eq!(big.get(3, 2), [0, 0, 255, 128]);
        assert_eq!(img.flatten_over([255, 255, 255]).get(0, 1), [255, 255, 255, 255]);
    }
}
