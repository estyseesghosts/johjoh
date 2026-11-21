//! SMDH writer and reader (https://3dbrew.org/wiki/SMDH).
//!
//! ```text
//! 0x0000 "SMDH", u16 version, u16 reserved
//! 0x0008 16 x { short 0x80, long 0x100, publisher 0x80 } UTF-16LE
//! 0x2008 settings: ratings[16], region u32, matchmaker u32+u64, flags u32,
//!        EULA u16, reserved u16, optimal banner frame f32/u32, CEC id u32
//! 0x2038 reserved u64
//! 0x2040 24x24 RGB565 tiled, 0x480 bytes
//! 0x24C0 48x48 RGB565 tiled, 0x1200 bytes; total 0x36C0
//! ```
//!
//! Defaults equal `bannertool makesmdh`'s (region free; visible, allow 3D,
//! record usage), so generic-art SMDHs are byte-identical to the ports'
//! current ones.

use johjoh_art::Rgba8Image;

use crate::CtrError;

pub const SMDH_SIZE: usize = 0x36C0;
pub const SMALL_OFFSET: usize = 0x2040;
pub const LARGE_OFFSET: usize = 0x24C0;
pub const REGION_FREE: u32 = 0x7FFF_FFFF;
pub const FLAG_VISIBLE: u32 = 0x0001;
pub const FLAG_ALLOW_3D: u32 = 0x0004;
pub const FLAG_RECORD_USAGE: u32 = 0x0100;
pub const SHORT_UNITS: usize = 0x40;
pub const LONG_UNITS: usize = 0x80;

/// SMDH language slots 0..11 (12..15 are unused by the system).
pub const LANGUAGES: [&str; 12] = [
    "Japanese",
    "English",
    "French",
    "German",
    "Italian",
    "Spanish",
    "Simplified Chinese",
    "Korean",
    "Dutch",
    "Portuguese",
    "Russian",
    "Traditional Chinese",
];

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SmdhTitle {
    pub short: String,
    pub long: String,
    pub publisher: String,
}

#[derive(Clone, Debug)]
pub struct Smdh {
    pub titles: [SmdhTitle; 16],
    pub region_lock: u32,
    pub flags: u32,
    /// RGB565, 3DS tiled order.
    pub small: Vec<u16>,
    pub large: Vec<u16>,
}

/// Index into a tiled 3DS image: 8x8 tiles row-major, Morton order inside.
pub fn tile_index(x: u32, y: u32, width: u32) -> usize {
    ((((y >> 3) * (width >> 3) + (x >> 3)) << 6)
        + ((x & 1) | ((y & 1) << 1) | ((x & 2) << 1) | ((y & 2) << 2) | ((x & 4) << 2) | ((y & 4) << 3))) as usize
}

/// RGBA -> RGB565 exactly as bannertool: channel * (alpha/255.0) as f32,
/// truncated, then truncated to 5/6/5 bits (premultiplied onto black).
pub fn rgb565_bannertool(px: [u8; 4]) -> u16 {
    let a = px[3] as f32 / 255.0;
    let r = (px[0] as f32 * a) as u8;
    let g = (px[1] as f32 * a) as u8;
    let b = (px[2] as f32 * a) as u8;
    (((r & !0x7) as u16) << 8) | (((g & !0x3) as u16) << 3) | ((b >> 3) as u16)
}

pub fn rgb565_to_rgb8(c: u16) -> [u8; 3] {
    let r = ((c >> 11) & 0x1F) as u8;
    let g = ((c >> 5) & 0x3F) as u8;
    let b = (c & 0x1F) as u8;
    [(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)]
}

pub fn tile_rgb565(img: &Rgba8Image) -> Vec<u16> {
    let mut out = vec![0u16; (img.width * img.height) as usize];
    for y in 0..img.height {
        for x in 0..img.width {
            out[tile_index(x, y, img.width)] = rgb565_bannertool(img.get(x, y));
        }
    }
    out
}

/// bannertool's 24x24 icon: 2x2 integer box average of the 48x48 RGBA.
pub fn bannertool_small_from_large(large: &Rgba8Image) -> Rgba8Image {
    let mut small = Rgba8Image::new(24, 24);
    for y in 0..24 {
        for x in 0..24 {
            let mut acc = [0u32; 4];
            for (ox, oy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = large.get(x * 2 + ox, y * 2 + oy);
                for c in 0..4 {
                    acc[c] += p[c] as u32;
                }
            }
            small.put(x, y, acc.map(|v| (v / 4) as u8));
        }
    }
    small
}

impl Smdh {
    /// Same strings in all 16 slots (what bannertool -s/-l/-p does).
    pub fn uniform(short: &str, long: &str, publisher: &str, small: &Rgba8Image, large: &Rgba8Image) -> Result<Smdh, CtrError> {
        let t = SmdhTitle { short: short.into(), long: long.into(), publisher: publisher.into() };
        Smdh::new(std::array::from_fn(|_| t.clone()), small, large)
    }

    pub fn new(titles: [SmdhTitle; 16], small: &Rgba8Image, large: &Rgba8Image) -> Result<Smdh, CtrError> {
        if (small.width, small.height) != (24, 24) || (large.width, large.height) != (48, 48) {
            return Err(CtrError::Smdh("icons must be 24x24 and 48x48".into()));
        }
        for t in &titles {
            check_len(&t.short, SHORT_UNITS, "short title")?;
            check_len(&t.long, LONG_UNITS, "long title")?;
            check_len(&t.publisher, SHORT_UNITS, "publisher")?;
        }
        Ok(Smdh {
            titles,
            region_lock: REGION_FREE,
            flags: FLAG_VISIBLE | FLAG_ALLOW_3D | FLAG_RECORD_USAGE,
            small: tile_rgb565(small),
            large: tile_rgb565(large),
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = vec![0u8; SMDH_SIZE];
        b[0..4].copy_from_slice(b"SMDH");
        for (i, t) in self.titles.iter().enumerate() {
            let base = 8 + i * 0x200;
            put_utf16(&mut b[base..base + 0x80], &t.short);
            put_utf16(&mut b[base + 0x80..base + 0x180], &t.long);
            put_utf16(&mut b[base + 0x180..base + 0x200], &t.publisher);
        }
        b[0x2018..0x201C].copy_from_slice(&self.region_lock.to_le_bytes());
        b[0x2028..0x202C].copy_from_slice(&self.flags.to_le_bytes());
        for (i, px) in self.small.iter().enumerate() {
            b[SMALL_OFFSET + i * 2..SMALL_OFFSET + i * 2 + 2].copy_from_slice(&px.to_le_bytes());
        }
        for (i, px) in self.large.iter().enumerate() {
            b[LARGE_OFFSET + i * 2..LARGE_OFFSET + i * 2 + 2].copy_from_slice(&px.to_le_bytes());
        }
        b
    }

    /// Independent read-back of an SMDH (used to verify our own output and
    /// the icon inside built CIAs).
    pub fn parse(b: &[u8]) -> Result<Smdh, CtrError> {
        if b.len() != SMDH_SIZE || &b[0..4] != b"SMDH" {
            return Err(CtrError::Smdh(format!("not an SMDH ({} bytes)", b.len())));
        }
        let titles = std::array::from_fn(|i| {
            let base = 8 + i * 0x200;
            SmdhTitle {
                short: get_utf16(&b[base..base + 0x80]),
                long: get_utf16(&b[base + 0x80..base + 0x180]),
                publisher: get_utf16(&b[base + 0x180..base + 0x200]),
            }
        });
        let words = |s: usize, n: usize| (0..n).map(|i| u16::from_le_bytes([b[s + i * 2], b[s + i * 2 + 1]])).collect();
        Ok(Smdh {
            titles,
            region_lock: u32::from_le_bytes(b[0x2018..0x201C].try_into().unwrap()),
            flags: u32::from_le_bytes(b[0x2028..0x202C].try_into().unwrap()),
            small: words(SMALL_OFFSET, 24 * 24),
            large: words(LARGE_OFFSET, 48 * 48),
        })
    }

    /// De-tiled RGB image of the large (48) or small (24) icon, for previews.
    pub fn icon_image(&self, large: bool) -> Rgba8Image {
        let (w, data) = if large { (48, &self.large) } else { (24, &self.small) };
        let mut img = Rgba8Image::new(w, w);
        for y in 0..w {
            for x in 0..w {
                let [r, g, bl] = rgb565_to_rgb8(data[tile_index(x, y, w)]);
                img.put(x, y, [r, g, bl, 255]);
            }
        }
        img
    }
}

fn check_len(s: &str, units: usize, what: &str) -> Result<(), CtrError> {
    let n = s.encode_utf16().count();
    if n >= units {
        return Err(CtrError::Smdh(format!("the {what} {s:?} is {n} UTF-16 units; the limit is {}", units - 1)));
    }
    Ok(())
}

fn put_utf16(dst: &mut [u8], s: &str) {
    for (i, u) in s.encode_utf16().take(dst.len() / 2 - 1).enumerate() {
        dst[i * 2..i * 2 + 2].copy_from_slice(&u.to_le_bytes());
    }
}

fn get_utf16(src: &[u8]) -> String {
    let units: Vec<u16> = src.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
    String::from_utf16_lossy(&units)
}

/// Truncate to fit an SMDH field by UTF-16 code units (never mid-surrogate).
pub fn fit(s: &str, units: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    for c in s.chars() {
        let k = c.len_utf16();
        if n + k > units - 1 {
            break;
        }
        out.push(c);
        n += k;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_order_is_a_bijection() {
        let mut seen = vec![false; 48 * 48];
        for y in 0..48 {
            for x in 0..48 {
                let i = tile_index(x, y, 48);
                assert!(!seen[i]);
                seen[i] = true;
            }
        }
        assert_eq!(tile_index(1, 0, 24), 1);
        assert_eq!(tile_index(0, 1, 24), 2);
        assert_eq!(tile_index(8, 0, 24), 64);
    }

    #[test]
    fn roundtrip() {
        let mut large = Rgba8Image::filled(48, 48, [255, 255, 255, 255]);
        large.put(47, 0, [255, 0, 0, 255]);
        large.put(0, 47, [0, 0, 0, 0]);
        let small = bannertool_small_from_large(&large);
        let s = Smdh::uniform("short é", "long", "pub", &small, &large).unwrap();
        let bytes = s.to_bytes();
        assert_eq!(bytes.len(), SMDH_SIZE);
        let back = Smdh::parse(&bytes).unwrap();
        assert_eq!(back.titles[15].short, "short é");
        assert_eq!(back.region_lock, REGION_FREE);
        let img = back.icon_image(true);
        assert_eq!(img.get(47, 0), [255, 0, 0, 255]);
        assert_eq!(img.get(0, 47), [0, 0, 0, 255], "transparent premultiplies to black");
        assert!(Smdh::uniform(&"x".repeat(64), "l", "p", &small, &large).is_err());
    }

    #[test]
    fn rgb565_edges() {
        assert_eq!(rgb565_bannertool([255, 255, 255, 255]), 0xFFFF);
        assert_eq!(rgb565_bannertool([255, 255, 255, 0]), 0);
        assert_eq!(rgb565_to_rgb8(0xFFFF), [255, 255, 255]);
        assert_eq!(fit("abcdef", 4), "abc");
    }
}
