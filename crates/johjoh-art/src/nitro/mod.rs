//! Bounded readers for the Nintendo "Nitro" resources inside a title archive
//! (docs/05 Stage A). Every read is checked against the member's length; a
//! malformed member is an error, never a panic or a guess.
//!
//! Layouts follow the NitroSystem runtime that loads these files in the
//! games themselves (decompiled in `pret/pokeheartgold`, `lib/NitroSystem`).

pub mod anim;
pub mod g2d;
pub mod model;
pub mod tex;

use crate::ArtError;

pub(crate) fn err(m: impl Into<String>) -> ArtError {
    ArtError::Decode(m.into())
}

pub(crate) fn bytes(d: &[u8], off: usize, len: usize) -> Result<&[u8], ArtError> {
    off.checked_add(len)
        .and_then(|end| d.get(off..end))
        .ok_or_else(|| {
            err(format!(
                "a read of {len} bytes at {off:#x} runs past the end ({:#x} bytes)",
                d.len()
            ))
        })
}

pub(crate) fn u8_at(d: &[u8], off: usize) -> Result<u8, ArtError> {
    Ok(bytes(d, off, 1)?[0])
}

pub(crate) fn u16_at(d: &[u8], off: usize) -> Result<u16, ArtError> {
    let b = bytes(d, off, 2)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

pub(crate) fn i16_at(d: &[u8], off: usize) -> Result<i16, ArtError> {
    Ok(u16_at(d, off)? as i16)
}

pub(crate) fn u32_at(d: &[u8], off: usize) -> Result<u32, ArtError> {
    let b = bytes(d, off, 4)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub(crate) fn i32_at(d: &[u8], off: usize) -> Result<i32, ArtError> {
    Ok(u32_at(d, off)? as i32)
}

/// One section of a Nitro file: its four-character kind and its bytes
/// (header included, so in-section offsets apply directly).
#[derive(Clone, Copy, Debug)]
pub struct Section<'a> {
    pub kind: [u8; 4],
    pub data: &'a [u8],
}

fn file_header(data: &[u8], magic: &[u8; 4]) -> Result<(usize, usize), ArtError> {
    let m = bytes(data, 0, 4)?;
    if m != magic {
        return Err(err(format!(
            "expected a {} resource, found {:?}",
            String::from_utf8_lossy(magic),
            String::from_utf8_lossy(m)
        )));
    }
    if u16_at(data, 4)? != 0xFEFF {
        return Err(err("the resource is not little-endian"));
    }
    let size = u32_at(data, 8)? as usize;
    if size > data.len() {
        return Err(err(format!(
            "the resource claims {size} bytes but has {}",
            data.len()
        )));
    }
    let header = u16_at(data, 12)? as usize;
    let count = u16_at(data, 14)? as usize;
    if header < 0x10 || count == 0 || count > 16 {
        return Err(err("the resource header is malformed"));
    }
    Ok((header, count))
}

fn section_at(data: &[u8], off: usize) -> Result<Section<'_>, ArtError> {
    let kind: [u8; 4] = bytes(data, off, 4)?.try_into().unwrap();
    let size = u32_at(data, off + 4)? as usize;
    if size < 8 {
        return Err(err("a resource section is truncated"));
    }
    Ok(Section {
        kind,
        data: bytes(data, off, size)?,
    })
}

/// G3D files (BMD0, BCA0, ...): a table of section offsets follows the header.
pub fn g3d_sections<'a>(data: &'a [u8], magic: &[u8; 4]) -> Result<Vec<Section<'a>>, ArtError> {
    let (header, count) = file_header(data, magic)?;
    (0..count)
        .map(|i| section_at(data, u32_at(data, header + i * 4)? as usize))
        .collect()
}

/// G2D files (RLCN, RGCN, RCSN): sections follow the header back to back.
pub fn g2d_sections<'a>(data: &'a [u8], magic: &[u8; 4]) -> Result<Vec<Section<'a>>, ArtError> {
    let (header, count) = file_header(data, magic)?;
    let mut off = header;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let s = section_at(data, off)?;
        off += s.data.len();
        out.push(s);
    }
    Ok(out)
}

pub fn find<'a>(sections: &[Section<'a>], kind: &[u8; 4]) -> Result<Section<'a>, ArtError> {
    sections
        .iter()
        .find(|s| &s.kind == kind)
        .copied()
        .ok_or_else(|| {
            err(format!(
                "the resource has no {} section",
                String::from_utf8_lossy(kind)
            ))
        })
}

/// A NitroSystem resource dictionary: up to 255 named, fixed-size entries.
#[derive(Clone, Debug)]
pub struct Dict<'a> {
    pub names: Vec<[u8; 16]>,
    pub entries: Vec<&'a [u8]>,
}

impl<'a> Dict<'a> {
    pub fn parse(d: &'a [u8], off: usize) -> Result<Dict<'a>, ArtError> {
        let count = u8_at(d, off + 1)? as usize;
        let block = u16_at(d, off + 2)? as usize;
        bytes(d, off, block)?;
        let eh = off + u16_at(d, off + 6)? as usize;
        let unit = u16_at(d, eh)? as usize;
        let names_at = eh + u16_at(d, eh + 2)? as usize;
        let mut names = Vec::with_capacity(count);
        let mut entries = Vec::with_capacity(count);
        for i in 0..count {
            entries.push(bytes(d, eh + 4 + unit * i, unit)?);
            names.push(bytes(d, names_at + 16 * i, 16)?.try_into().unwrap());
        }
        Ok(Dict { names, entries })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn index_of(&self, name: &[u8; 16]) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    /// The u32 at the start of entry `i` (most dictionaries store an offset).
    pub fn offset(&self, i: usize) -> Result<usize, ArtError> {
        Ok(u32_at(self.entries[i], 0)? as usize)
    }
}

pub fn name_str(n: &[u8; 16]) -> String {
    let end = n.iter().position(|&b| b == 0).unwrap_or(16);
    String::from_utf8_lossy(&n[..end]).into_owned()
}

#[cfg(test)]
pub(crate) mod testutil {
    //! Writers for synthetic Nitro resources (tests only; no game data).

    pub fn dict(names: &[&str], unit: usize, entries: &[Vec<u8>]) -> Vec<u8> {
        let n = names.len();
        let tree = 8 + (n + 1) * 4;
        let mut d = vec![0u8; tree];
        d[1] = n as u8;
        d[4..6].copy_from_slice(&8u16.to_le_bytes());
        d[6..8].copy_from_slice(&(tree as u16).to_le_bytes());
        d.extend_from_slice(&(unit as u16).to_le_bytes());
        d.extend_from_slice(&((4 + unit * n) as u16).to_le_bytes());
        for e in entries {
            let mut e = e.clone();
            e.resize(unit, 0);
            d.extend_from_slice(&e);
        }
        for name in names {
            let mut b = [0u8; 16];
            b[..name.len()].copy_from_slice(name.as_bytes());
            d.extend_from_slice(&b);
        }
        let len = d.len() as u16;
        d[2..4].copy_from_slice(&len.to_le_bytes());
        d
    }

    pub fn file(magic: &[u8; 4], sections: &[Vec<u8>], g3d: bool) -> Vec<u8> {
        let header = if g3d { 0x10 + 4 * sections.len() } else { 0x10 };
        let mut out = Vec::new();
        out.extend_from_slice(magic);
        out.extend_from_slice(&0xFEFFu16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0x10u16.to_le_bytes());
        out.extend_from_slice(&(sections.len() as u16).to_le_bytes());
        let mut off = header;
        if g3d {
            for s in sections {
                out.extend_from_slice(&(off as u32).to_le_bytes());
                off += s.len();
            }
        }
        for s in sections {
            out.extend_from_slice(s);
        }
        let len = out.len() as u32;
        out[8..12].copy_from_slice(&len.to_le_bytes());
        out
    }

    pub fn section(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut s = kind.to_vec();
        s.extend_from_slice(&((body.len() + 8) as u32).to_le_bytes());
        s.extend_from_slice(body);
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dict_roundtrip_and_bounds() {
        let d = testutil::dict(
            &["alpha", "beta"],
            4,
            &[7u32.to_le_bytes().to_vec(), 9u32.to_le_bytes().to_vec()],
        );
        let p = Dict::parse(&d, 0).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(name_str(&p.names[1]), "beta");
        assert_eq!(p.offset(1).unwrap(), 9);
        let mut want = [0u8; 16];
        want[..5].copy_from_slice(b"alpha");
        assert_eq!(p.index_of(&want), Some(0));
        assert!(Dict::parse(&d[..d.len() - 4], 0).is_err());
    }

    #[test]
    fn file_sections() {
        let f = testutil::file(b"BMD0", &[testutil::section(b"MDL0", &[1, 2, 3, 4])], true);
        let s = g3d_sections(&f, b"BMD0").unwrap();
        assert_eq!(&s[0].kind, b"MDL0");
        assert_eq!(s[0].data.len(), 12);
        assert!(g3d_sections(&f, b"BCA0").is_err());
        let g = testutil::file(
            b"RLCN",
            &[
                testutil::section(b"TTLP", &[0; 8]),
                testutil::section(b"PMCP", &[0; 4]),
            ],
            false,
        );
        let s = g2d_sections(&g, b"RLCN").unwrap();
        assert_eq!(&s[1].kind, b"PMCP");
        assert!(find(&s, b"TTLP").is_ok());
        assert!(find(&s, b"RAHC").is_err());
    }
}
