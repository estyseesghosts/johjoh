//! Bounded NARC (Nitro archive) reader: member-level slices, no copies.

use crate::{u16le, u32le, RomError};

#[derive(Debug)]
pub struct Narc<'a> {
    data: &'a [u8],
    members: Vec<(usize, usize)>,
}

fn section<'a>(data: &'a [u8], at: usize, magic: &[u8; 4]) -> Result<(&'a [u8], usize), RomError> {
    if at + 8 > data.len() || &data[at..at + 4] != magic {
        return Err(RomError::malformed(format!(
            "NARC: expected a {} section at {at:#x}",
            String::from_utf8_lossy(magic)
        )));
    }
    let size = u32le(data, at + 4) as usize;
    let end = at.checked_add(size).filter(|&e| e <= data.len() && size >= 8);
    let end = end.ok_or_else(|| RomError::malformed(format!("NARC: the {} section overruns the archive", String::from_utf8_lossy(magic))))?;
    Ok((&data[at..end], end))
}

impl<'a> Narc<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Narc<'a>, RomError> {
        if data.len() < 0x10 || &data[0..4] != b"NARC" {
            return Err(RomError::malformed("not a NARC archive"));
        }
        if u16le(data, 4) != 0xFFFE {
            return Err(RomError::malformed("NARC: unsupported byte order"));
        }
        let header_size = u16le(data, 0x0C) as usize;
        if header_size < 0x10 || header_size > data.len() {
            return Err(RomError::malformed("NARC: invalid header size"));
        }
        let (btaf, after_btaf) = section(data, header_size, b"BTAF")?;
        let (_btnf, after_btnf) = section(data, after_btaf, b"BTNF")?;
        let (gmif, _) = section(data, after_btnf, b"GMIF")?;
        let count = u16le(btaf, 8) as usize;
        if 12 + count * 8 > btaf.len() {
            return Err(RomError::malformed("NARC: the allocation table is truncated"));
        }
        let gmif_data = after_btnf + 8;
        let gmif_len = gmif.len() - 8;
        let mut members = Vec::with_capacity(count);
        for i in 0..count {
            let s = u32le(btaf, 12 + i * 8) as usize;
            let e = u32le(btaf, 16 + i * 8) as usize;
            if e < s || e > gmif_len {
                return Err(RomError::malformed(format!("NARC: member {i} lies outside the archive")));
            }
            members.push((gmif_data + s, gmif_data + e));
        }
        Ok(Narc { data, members })
    }

    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    pub fn member(&self, index: usize) -> Result<&'a [u8], RomError> {
        let (s, e) = *self
            .members
            .get(index)
            .ok_or_else(|| RomError::malformed(format!("NARC: no member {index} (it has {})", self.members.len())))?;
        Ok(&self.data[s..e])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(members: &[&[u8]]) -> Vec<u8> {
        let mut gmif = Vec::new();
        let mut btaf = Vec::new();
        for m in members {
            btaf.extend((gmif.len() as u32).to_le_bytes());
            gmif.extend_from_slice(m);
            btaf.extend((gmif.len() as u32).to_le_bytes());
            while gmif.len() % 4 != 0 {
                gmif.push(0xFF);
            }
        }
        let mut out = b"NARC".to_vec();
        out.extend([0xFE, 0xFF, 0x00, 0x01]);
        out.extend(0u32.to_le_bytes()); // patched below
        out.extend(0x10u16.to_le_bytes());
        out.extend(3u16.to_le_bytes());
        out.extend(b"BTAF");
        out.extend(((12 + btaf.len()) as u32).to_le_bytes());
        out.extend((members.len() as u16).to_le_bytes());
        out.extend([0, 0]);
        out.extend(&btaf);
        out.extend(b"BTNF");
        out.extend(16u32.to_le_bytes());
        out.extend(4u32.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(b"GMIF");
        out.extend(((8 + gmif.len()) as u32).to_le_bytes());
        out.extend(&gmif);
        let n = out.len() as u32;
        out[8..12].copy_from_slice(&n.to_le_bytes());
        out
    }

    #[test]
    fn reads_members() {
        let data = build(&[b"abc", b"", b"hello"]);
        let narc = Narc::parse(&data).unwrap();
        assert_eq!(narc.len(), 3);
        assert_eq!(narc.member(0).unwrap(), b"abc");
        assert_eq!(narc.member(1).unwrap(), b"");
        assert_eq!(narc.member(2).unwrap(), b"hello");
        assert!(narc.member(3).is_err());
    }

    #[test]
    fn rejects_out_of_bounds_member() {
        let mut data = build(&[b"abc"]);
        // BTAF end of member 0 -> huge
        let at = 0x10 + 16;
        data[at..at + 4].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        assert!(Narc::parse(&data).is_err());
        assert!(Narc::parse(&data[..20]).is_err());
    }
}
