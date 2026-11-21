//! NDS icon/title banner (header +0x68), docs/04.
//!
//! Layout (GBATEK): version u16, CRC16s, 32x32 4bpp tiled icon at 0x20,
//! 16-colour BGR555 palette at 0x220, 0x100-byte UTF-16 titles from 0x240 in
//! the order Japanese, English, French, German, Italian, Spanish, then
//! Chinese (v2+) and Korean (v3+). DSi animated icons (v0x103) are parsed
//! for CRC only; their animation is roadmap work.

use std::io::{Read, Seek};

use johjoh_rom::{crc::crc16, read_bounded, VerifiedRom};

use crate::{ArtError, Rgba8Image};

pub const DS_LANGUAGES: [&str; 8] = ["Japanese", "English", "French", "German", "Italian", "Spanish", "Chinese", "Korean"];

#[derive(Clone, Debug)]
pub struct NdsBanner {
    pub version: u16,
    /// Indexed 32x32 icon (palette indices, row-major, de-tiled).
    pub icon_indices: [u8; 32 * 32],
    /// BGR555 palette; index 0 is transparent.
    pub palette: [u16; 16],
    /// Titles present in this banner version, by DS language index.
    pub titles: Vec<Option<String>>,
}

fn banner_len(version: u16) -> Option<usize> {
    match version {
        0x0001 => Some(0x840),
        0x0002 => Some(0x940),
        0x0003 => Some(0xA40),
        0x0103 => Some(0x23C0),
        _ => None,
    }
}

fn bad(m: impl Into<String>) -> ArtError {
    ArtError::Banner(m.into())
}

impl NdsBanner {
    pub fn read_from_rom(rom: &VerifiedRom) -> Result<NdsBanner, ArtError> {
        let mut f = rom.open()?;
        Self::read(&mut f, rom.header.banner_offset(), rom.length)
    }

    pub fn read<R: Read + Seek>(r: &mut R, offset: u32, length: u64) -> Result<NdsBanner, ArtError> {
        if offset == 0 {
            return Err(bad("the ROM has no icon/title banner"));
        }
        if offset < 0x200 || offset % 4 != 0 {
            return Err(bad(format!("the banner offset {offset:#x} is invalid")));
        }
        let head = read_bounded(r, offset as u64, 2, length)?;
        let version = u16::from_le_bytes([head[0], head[1]]);
        let len = banner_len(version).ok_or_else(|| bad(format!("unknown banner version {version:#06x}")))?;
        let data = read_bounded(r, offset as u64, len as u64, length)?;
        Self::parse(&data)
    }

    pub fn parse(data: &[u8]) -> Result<NdsBanner, ArtError> {
        if data.len() < 0x840 {
            return Err(bad("the banner is truncated"));
        }
        let version = u16::from_le_bytes([data[0], data[1]]);
        let len = banner_len(version).ok_or_else(|| bad(format!("unknown banner version {version:#06x}")))?;
        if data.len() < len {
            return Err(bad("the banner is truncated"));
        }
        let crc_at = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
        let mut checks = vec![(2usize, 0x20usize, 0x840usize)];
        if version >= 2 {
            checks.push((4, 0x20, 0x940));
        }
        if version >= 3 {
            checks.push((6, 0x20, 0xA40));
        }
        if version == 0x0103 {
            checks.push((8, 0x1240, 0x23C0));
        }
        for (at, s, e) in checks {
            if crc16(&data[s..e]) != crc_at(at) {
                return Err(bad(format!("banner CRC at +{at:#x} does not match; the banner is damaged or was modified")));
            }
        }

        let mut icon_indices = [0u8; 32 * 32];
        for tile in 0..16 {
            let (tx, ty) = (tile % 4, tile / 4);
            for row in 0..8 {
                for col in 0..8 {
                    let byte = data[0x20 + tile * 32 + row * 4 + col / 2];
                    let idx = if col % 2 == 0 { byte & 0x0F } else { byte >> 4 };
                    icon_indices[(ty * 8 + row) * 32 + tx * 8 + col] = idx;
                }
            }
        }
        let mut palette = [0u16; 16];
        for (i, p) in palette.iter_mut().enumerate() {
            *p = u16::from_le_bytes([data[0x220 + i * 2], data[0x221 + i * 2]]);
        }
        let count = match version {
            1 => 6,
            2 => 7,
            _ => 8,
        };
        let titles = (0..8)
            .map(|i| (i < count).then(|| decode_title(&data[0x240 + i * 0x100..0x340 + i * 0x100])))
            .collect();
        Ok(NdsBanner { version, icon_indices, palette, titles })
    }

    pub fn english_title(&self) -> &str {
        self.titles[1].as_deref().unwrap_or("")
    }

    /// The 32x32 icon as straight-alpha RGBA; index 0 is fully transparent.
    pub fn icon_rgba(&self) -> Rgba8Image {
        let mut img = Rgba8Image::new(32, 32);
        for (i, &idx) in self.icon_indices.iter().enumerate() {
            let rgba = if idx == 0 {
                [0, 0, 0, 0]
            } else {
                let [r, g, b] = bgr555_to_rgb8(self.palette[idx as usize]);
                [r, g, b, 255]
            };
            img.put((i % 32) as u32, (i / 32) as u32, rgba);
        }
        img
    }
}

/// 5-bit to 8-bit by bit replication: 0 -> 0, 31 -> 255, exact inverse of >>3.
pub fn bgr555_to_rgb8(c: u16) -> [u8; 3] {
    let e = |v: u16| {
        let v = (v & 0x1F) as u8;
        (v << 3) | (v >> 2)
    };
    [e(c), e(c >> 5), e(c >> 10)]
}

/// UTF-16LE, terminated by the first NUL or the field end. Unpaired
/// surrogates become U+FFFD rather than failing.
fn decode_title(raw: &[u8]) -> String {
    let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
    String::from_utf16_lossy(&units)
}

/// Title normalisation policy (documented in docs/04 and README):
/// lines are split on LF (CR dropped), trimmed, empty lines removed. With two
/// or more lines the last is the DS publisher line; the remaining lines are
/// joined with a single space to form the title.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NormalizedTitle {
    pub title: String,
    pub publisher_line: Option<String>,
}

pub fn normalize_title(raw: &str) -> NormalizedTitle {
    let lines: Vec<&str> = raw.split('\n').map(|l| l.trim_matches(|c: char| c == '\r' || c.is_whitespace())).filter(|l| !l.is_empty()).collect();
    match lines.len() {
        0 => NormalizedTitle { title: String::new(), publisher_line: None },
        1 => NormalizedTitle { title: lines[0].to_string(), publisher_line: None },
        n => NormalizedTitle { title: lines[..n - 1].join(" "), publisher_line: Some(lines[n - 1].to_string()) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic(version: u16) -> Vec<u8> {
        let len = banner_len(version).unwrap();
        let mut d = vec![0u8; len];
        d[0..2].copy_from_slice(&version.to_le_bytes());
        // Tile 0 pixel (0,0) = idx 1, tile 3 (top-right) pixel (7,0) = idx 2,
        // tile 12 (bottom-left) pixel (0,7) = idx 3, tile 15 pixel (7,7) = 4.
        d[0x20] = 0x01;
        d[0x20 + 3 * 32 + 3] = 0x20;
        d[0x20 + 12 * 32 + 7 * 4] = 0x03;
        d[0x20 + 15 * 32 + 7 * 4 + 3] = 0x40;
        let pal: [u16; 5] = [0x7FFF, 0x001F, 0x03E0, 0x7C00, 0x7FFF];
        for (i, p) in pal.iter().enumerate() {
            d[0x220 + i * 2..0x222 + i * 2].copy_from_slice(&p.to_le_bytes());
        }
        let t: Vec<u8> = "POKéMON\nTest Version\nNintendo".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        d[0x340..0x340 + t.len()].copy_from_slice(&t);
        let c = crc16(&d[0x20..0x840]);
        d[2..4].copy_from_slice(&c.to_le_bytes());
        if version >= 2 {
            let c = crc16(&d[0x20..0x940]);
            d[4..6].copy_from_slice(&c.to_le_bytes());
        }
        if version >= 3 {
            let c = crc16(&d[0x20..0xA40]);
            d[6..8].copy_from_slice(&c.to_le_bytes());
        }
        d
    }

    #[test]
    fn decodes_tile_order_palette_and_title() {
        let b = NdsBanner::parse(&synthetic(1)).unwrap();
        let img = b.icon_rgba();
        assert_eq!(img.get(0, 0), [255, 0, 0, 255]);
        assert_eq!(img.get(31, 0), [0, 255, 0, 255]);
        assert_eq!(img.get(0, 31), [0, 0, 255, 255]);
        assert_eq!(img.get(31, 31), [255, 255, 255, 255]);
        assert_eq!(img.get(5, 5), [0, 0, 0, 0], "index 0 is transparent");
        assert_eq!(b.english_title(), "POKéMON\nTest Version\nNintendo");
        assert_eq!(b.titles.len(), 8);
        assert!(b.titles[6].is_none());
        let n = normalize_title(b.english_title());
        assert_eq!(n.title, "POKéMON Test Version");
        assert_eq!(n.publisher_line.as_deref(), Some("Nintendo"));
    }

    #[test]
    fn rejects_bad_crc_and_version() {
        let mut d = synthetic(2);
        d[0x400] ^= 1;
        assert!(NdsBanner::parse(&d).is_err());
        let mut d = synthetic(1);
        d[0] = 9;
        assert!(NdsBanner::parse(&d).is_err());
        assert!(NdsBanner::parse(&d[..0x100]).is_err());
        assert!(NdsBanner::parse(&synthetic(3)).is_ok());
    }

    #[test]
    fn rgb555_edges() {
        assert_eq!(bgr555_to_rgb8(0), [0, 0, 0]);
        assert_eq!(bgr555_to_rgb8(0x7FFF), [255, 255, 255]);
        for v in 0..32u16 {
            assert_eq!(bgr555_to_rgb8(v)[0] >> 3, v as u8);
        }
    }
}
