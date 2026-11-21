//! 2D background resources: NCLR palettes, NCGR character (tile) data and
//! NSCR screen (tile map) data, as the BG loaders copy them into VRAM.

use super::{bytes, err, find, g2d_sections, u16_at, u32_at};
use crate::ArtError;

/// BGR555 colours exactly as stored (the whole data block).
#[derive(Clone, Debug)]
pub struct Palette {
    pub colors: Vec<u16>,
}

pub fn parse_nclr(data: &[u8]) -> Result<Palette, ArtError> {
    let s = find(&g2d_sections(data, b"RLCN")?, b"TTLP")?.data;
    let size = u32_at(s, 0x10)? as usize;
    let raw = 8 + u32_at(s, 0x14)? as usize;
    let b = bytes(s, raw, size)?;
    Ok(Palette {
        colors: b
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect(),
    })
}

/// Raw character data (4bpp or 8bpp tiles), loaded at tile 0 of a BG.
#[derive(Clone, Debug)]
pub struct Chars {
    pub bpp8: bool,
    pub data: Vec<u8>,
}

pub fn parse_ncgr(data: &[u8]) -> Result<Chars, ArtError> {
    let s = find(&g2d_sections(data, b"RGCN")?, b"RAHC")?.data;
    let fmt = u32_at(s, 0x0C)?;
    let bpp8 = match fmt {
        3 => false,
        4 => true,
        f => return Err(err(format!("unsupported character format {f}"))),
    };
    let size = u32_at(s, 0x18)? as usize;
    let raw = 8 + u32_at(s, 0x1C)? as usize;
    Ok(Chars {
        bpp8,
        data: bytes(s, raw, size)?.to_vec(),
    })
}

/// Screen data: tile map entries as stored (tile 0-9, h-flip 10, v-flip 11,
/// palette 12-15), copied to the start of the BG's map buffer.
#[derive(Clone, Debug)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    pub entries: Vec<u16>,
}

pub fn parse_nscr(data: &[u8]) -> Result<Screen, ArtError> {
    let s = find(&g2d_sections(data, b"RCSN")?, b"NRCS")?.data;
    let width = u16_at(s, 8)? as u32;
    let height = u16_at(s, 10)? as u32;
    let size = u32_at(s, 0x10)? as usize;
    let b = bytes(s, 0x14, size)?;
    Ok(Screen {
        width,
        height,
        entries: b
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect(),
    })
}

#[cfg(test)]
pub(crate) mod fixtures {
    use crate::nitro::testutil::{file, section};

    pub fn nclr(colors: &[u16]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&4u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&((colors.len() * 2) as u32).to_le_bytes());
        body.extend_from_slice(&0x10u32.to_le_bytes());
        for c in colors {
            body.extend_from_slice(&c.to_le_bytes());
        }
        file(b"RLCN", &[section(b"TTLP", &body)], false)
    }

    pub fn ncgr(bpp8: bool, data: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&0xFFFFu16.to_le_bytes());
        body.extend_from_slice(&0xFFFFu16.to_le_bytes());
        body.extend_from_slice(&(if bpp8 { 4u32 } else { 3 }).to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&(data.len() as u32).to_le_bytes());
        body.extend_from_slice(&0x18u32.to_le_bytes());
        body.extend_from_slice(data);
        file(b"RGCN", &[section(b"RAHC", &body)], false)
    }

    pub fn nscr(w: u16, h: u16, entries: &[u16]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&w.to_le_bytes());
        body.extend_from_slice(&h.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&((entries.len() * 2) as u32).to_le_bytes());
        for e in entries {
            body.extend_from_slice(&e.to_le_bytes());
        }
        file(b"RCSN", &[section(b"NRCS", &body)], false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_g2d_roundtrip() {
        assert_eq!(
            parse_nclr(&fixtures::nclr(&[0x7FFF, 0x001F]))
                .unwrap()
                .colors,
            vec![0x7FFF, 0x001F]
        );
        let c = parse_ncgr(&fixtures::ncgr(false, &[0x21; 32])).unwrap();
        assert!(!c.bpp8);
        assert_eq!(c.data.len(), 32);
        let s = parse_nscr(&fixtures::nscr(256, 192, &[1, 0x0C01])).unwrap();
        assert_eq!((s.width, s.height, s.entries[1]), (256, 192, 0x0C01));
        assert!(parse_nclr(&fixtures::ncgr(false, &[])).is_err());
    }
}
