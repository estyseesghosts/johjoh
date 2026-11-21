//! Minimal read-only CIA/TMD/NCCH/ExeFS inspector (docs/08 "Independent
//! verification after makerom"). makerom's exit code alone is not trusted.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::smdh::{Smdh, SMDH_SIZE};
use crate::CtrError;

#[derive(Clone, Debug)]
pub struct CiaReport {
    pub title_id: u64,
    pub title_version: u16,
    pub content_count: u16,
    pub program_id: u64,
    pub product_code: String,
    pub exefs_files: Vec<(String, u32)>,
    pub has_romfs: bool,
    pub no_crypto: bool,
    pub icon: Vec<u8>,
    pub banner_magic: [u8; 4],
    pub banner_size: u32,
    pub meta_icon: Option<Vec<u8>>,
    pub size: u64,
}

impl CiaReport {
    pub fn version_triplet(&self) -> [u8; 3] {
        let v = self.title_version;
        [(v >> 10) as u8, ((v >> 4) & 0x3F) as u8, (v & 0xF) as u8]
    }
}

fn bad(m: impl Into<String>) -> CtrError {
    CtrError::Inspect(m.into())
}

fn align64(v: u64) -> u64 {
    (v + 63) & !63
}

fn read_at(f: &mut File, off: u64, len: usize, limit: u64) -> Result<Vec<u8>, CtrError> {
    if off.checked_add(len as u64).is_none_or(|e| e > limit) || len > (64 << 20) {
        return Err(bad(format!("a {len}-byte structure at {off:#x} lies outside the file")));
    }
    f.seek(SeekFrom::Start(off))?;
    let mut b = vec![0u8; len];
    f.read_exact(&mut b)?;
    Ok(b)
}

fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn be16(b: &[u8], o: usize) -> u16 {
    u16::from_be_bytes(b[o..o + 2].try_into().unwrap())
}

fn sig_len(sig_type: u32) -> Option<usize> {
    // Signature + padding to 0x40 alignment.
    match sig_type {
        0x10000 | 0x10003 => Some(0x200 + 0x3C),
        0x10001 | 0x10004 => Some(0x100 + 0x3C),
        0x10002 | 0x10005 => Some(0x3C + 0x40),
        _ => None,
    }
}

pub fn inspect(path: &Path) -> Result<CiaReport, CtrError> {
    let mut f = File::open(path)?;
    let size = f.metadata()?.len();
    let h = read_at(&mut f, 0, 0x20, size)?;
    let hdr_size = le32(&h, 0) as u64;
    let cert = le32(&h, 8) as u64;
    let tik = le32(&h, 0x0C) as u64;
    let tmd_size = le32(&h, 0x10) as u64;
    let meta_size = le32(&h, 0x14) as u64;
    let content_size = u64::from_le_bytes(h[0x18..0x20].try_into().unwrap());
    if hdr_size != 0x2020 {
        return Err(bad(format!("unexpected CIA header size {hdr_size:#x}")));
    }
    let cert_off = align64(hdr_size);
    let tik_off = align64(cert_off + cert);
    let tmd_off = align64(tik_off + tik);
    let content_off = align64(tmd_off + tmd_size);
    let meta_off = align64(content_off + content_size);

    let tmd = read_at(&mut f, tmd_off, tmd_size as usize, size)?;
    if tmd.len() < 4 {
        return Err(bad("the TMD is truncated"));
    }
    let sig_type = u32::from_be_bytes(tmd[0..4].try_into().unwrap());
    let body = 4 + sig_len(sig_type).ok_or_else(|| bad(format!("unknown TMD signature type {sig_type:#x}")))?;
    if tmd.len() < body + 0xC4 + 0x900 {
        return Err(bad("the TMD is truncated"));
    }
    let title_id = u64::from_be_bytes(tmd[body + 0x4C..body + 0x54].try_into().unwrap());
    let title_version = be16(&tmd, body + 0x9C);
    let content_count = be16(&tmd, body + 0x9E);
    let chunks = body + 0xC4 + 0x900;
    if content_count == 0 || tmd.len() < chunks + 0x30 * content_count as usize {
        return Err(bad("the TMD lists no content"));
    }
    let c0_size = u64::from_be_bytes(tmd[chunks + 8..chunks + 16].try_into().unwrap());

    let ncch = read_at(&mut f, content_off, 0x200, size)?;
    if &ncch[0x100..0x104] != b"NCCH" {
        return Err(bad("content 0 is not an NCCH (encrypted or damaged?)"));
    }
    let flags = &ncch[0x188..0x190];
    let unit = 0x200u64 << flags[6];
    let no_crypto = flags[7] & 0x04 != 0;
    let program_id = u64::from_le_bytes(ncch[0x118..0x120].try_into().unwrap());
    let product_code = String::from_utf8_lossy(&ncch[0x150..0x160]).trim_end_matches('\0').to_string();
    let exefs_off = le32(&ncch, 0x1A0) as u64 * unit;
    let romfs_size = le32(&ncch, 0x1B4);
    if exefs_off == 0 || exefs_off + 0x200 > c0_size {
        return Err(bad("the NCCH has no ExeFS"));
    }
    let exefs = content_off + exefs_off;
    let eh = read_at(&mut f, exefs, 0x200, size)?;
    let mut files = Vec::new();
    let mut icon = None;
    let mut banner = None;
    for i in 0..10 {
        let e = &eh[i * 16..i * 16 + 16];
        if e[0] == 0 {
            continue;
        }
        let name = String::from_utf8_lossy(&e[..8]).trim_end_matches('\0').to_string();
        let (off, len) = (le32(e, 8) as u64, le32(e, 12));
        files.push((name.clone(), len));
        match name.as_str() {
            "icon" => icon = Some(read_at(&mut f, exefs + 0x200 + off, len as usize, size)?),
            "banner" => banner = Some((read_at(&mut f, exefs + 0x200 + off, 4.min(len as usize), size)?, len)),
            _ => {}
        }
    }
    let icon = icon.ok_or_else(|| bad("the ExeFS has no icon"))?;
    let (bm, banner_size) = banner.ok_or_else(|| bad("the ExeFS has no banner"))?;
    let mut banner_magic = [0u8; 4];
    banner_magic[..bm.len()].copy_from_slice(&bm);

    let meta_icon = if meta_size >= 0x400 + SMDH_SIZE as u64 {
        Some(read_at(&mut f, meta_off + 0x400, SMDH_SIZE, size)?)
    } else {
        None
    };
    Ok(CiaReport {
        title_id,
        title_version,
        content_count,
        program_id,
        product_code,
        exefs_files: files,
        has_romfs: romfs_size != 0,
        no_crypto,
        icon,
        banner_magic,
        banner_size,
        meta_icon,
        size,
    })
}

/// Expectations for a forwarder CIA built for a given profile.
pub struct Expected<'a> {
    pub title_id: u64,
    pub product_code: &'a str,
    pub version: [u8; 3],
    pub smdh: &'a [u8],
}

pub fn check(report: &CiaReport, exp: &Expected) -> Result<(), CtrError> {
    let mut problems = Vec::new();
    if report.title_id != exp.title_id {
        problems.push(format!("title ID {:016X}, expected {:016X}", report.title_id, exp.title_id));
    }
    if report.program_id != exp.title_id {
        problems.push(format!("NCCH program ID {:016X}, expected {:016X}", report.program_id, exp.title_id));
    }
    if report.product_code != exp.product_code {
        problems.push(format!("product code {:?}, expected {:?}", report.product_code, exp.product_code));
    }
    if report.version_triplet() != exp.version {
        problems.push(format!("version {:?}, expected {:?}", report.version_triplet(), exp.version));
    }
    if report.content_count != 1 {
        problems.push(format!("{} contents, a forwarder has exactly 1", report.content_count));
    }
    if report.has_romfs {
        problems.push("it has a RomFS; a forwarder carries no data".into());
    }
    if report.icon != exp.smdh {
        problems.push("the ExeFS icon is not the SMDH johjoh generated".into());
    }
    if let Some(meta) = &report.meta_icon {
        if meta != exp.smdh {
            problems.push("the CIA meta icon is not the SMDH johjoh generated".into());
        }
    }
    if Smdh::parse(&report.icon).is_err() {
        problems.push("the ExeFS icon is not a valid SMDH".into());
    }
    if &report.banner_magic != b"CBMD" {
        problems.push("the ExeFS banner is not a CBMD banner".into());
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(CtrError::Inspect(problems.join("; ")))
    }
}
