//! PLATPAK v1 (docs/01 "Shared PAK v1 on disk", docs/03 "Exact writer contract").
//!
//! ```text
//! 0x00  8   b"PLATPAK\0"
//! 0x08  4   version 1 (LE)
//! 0x0C  32  build ID, UTF-8, NUL-padded
//! 0x2C  20  source ROM SHA-1 (raw)
//! 0x40  4   record count
//! 0x44  12n (file ID, absolute offset, length) LE u32, sorted by ID
//! then payloads in ID order, each starting 4-aligned, zero padded
//! ```

// Rust 1.98 added this lint after the byte-exact writer was verified; the
// format is frozen, so keep the original chunking rather than risk parity.
#![allow(clippy::chunks_exact_to_as_chunks)]

use std::io::{Read, Seek, SeekFrom, Write};

use johjoh_rom::FileEntry;
use sha2::{Digest, Sha256};

pub const MAGIC: &[u8; 8] = b"PLATPAK\0";
pub const VERSION: u32 = 1;
pub const BUILD_ID_BYTES: usize = 32;
pub const HEADER_SIZE: u64 = 68;
pub const ENTRY_SIZE: u64 = 12;
const CHUNK: usize = 1 << 20;

#[derive(Debug, thiserror::Error)]
pub enum PakError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("cancelled")]
    Cancelled,
}

fn invalid(m: impl Into<String>) -> PakError {
    PakError::Invalid(m.into())
}

pub fn align4(v: u64) -> u64 {
    (v + 3) & !3
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Record {
    pub id: u32,
    pub offset: u32,
    pub size: u32,
    pub source_offset: u32,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub records: Vec<Record>,
    pub total_size: u64,
}

pub fn build_id_bytes(id: &str) -> Result<[u8; BUILD_ID_BYTES], PakError> {
    let raw = id.as_bytes();
    if raw.is_empty() || raw.contains(&0) || raw.len() > BUILD_ID_BYTES {
        return Err(invalid("Build ID must be 1..32 UTF-8 bytes without NUL"));
    }
    let mut out = [0u8; BUILD_ID_BYTES];
    out[..raw.len()].copy_from_slice(raw);
    Ok(out)
}

/// Plan every offset in u64 before writing anything; refuse u32 overflow.
pub fn plan(entries: &[FileEntry]) -> Result<Layout, PakError> {
    let mut sorted: Vec<&FileEntry> = entries.iter().collect();
    sorted.sort_by_key(|e| e.id);
    if sorted.windows(2).any(|w| w[0].id == w[1].id) {
        return Err(invalid("NitroFS file IDs must be unique"));
    }
    let max = u32::MAX as u64;
    let mut offset = align4(HEADER_SIZE + ENTRY_SIZE * sorted.len() as u64);
    let mut records = Vec::with_capacity(sorted.len());
    for e in sorted {
        let end = offset + e.size as u64;
        if offset > max || end > max {
            return Err(invalid("Pack exceeds 32-bit offset/size limit"));
        }
        records.push(Record { id: e.id, offset: offset as u32, size: e.size, source_offset: e.offset });
        offset = align4(end);
        if offset > max {
            return Err(invalid("Pack exceeds 32-bit offset/size limit"));
        }
    }
    Ok(Layout { records, total_size: offset })
}

fn zeros<W: Write>(w: &mut W, n: u64) -> std::io::Result<()> {
    const Z: [u8; 4] = [0; 4];
    let mut left = n;
    while left > 0 {
        let k = left.min(4);
        w.write_all(&Z[..k as usize])?;
        left -= k;
    }
    Ok(())
}

/// Per-record SHA-256 of payloads as copied from the source.
pub type PayloadDigests = Vec<[u8; 32]>;

/// Stream a pack from `source` (the verified ROM) into `out`.
///
/// `progress(done_bytes, total_bytes)` returns `false` to cancel; it is
/// called per record, so per-file granularity (~1000 calls) is bounded.
pub fn write<R: Read + Seek, W: Write>(
    source: &mut R,
    layout: &Layout,
    build_id: &str,
    rom_sha1: &[u8; 20],
    out: &mut W,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<PayloadDigests, PakError> {
    let bid = build_id_bytes(build_id)?;
    out.write_all(MAGIC)?;
    out.write_all(&VERSION.to_le_bytes())?;
    out.write_all(&bid)?;
    out.write_all(rom_sha1)?;
    out.write_all(&(layout.records.len() as u32).to_le_bytes())?;
    for r in &layout.records {
        out.write_all(&r.id.to_le_bytes())?;
        out.write_all(&r.offset.to_le_bytes())?;
        out.write_all(&r.size.to_le_bytes())?;
    }
    let mut written = HEADER_SIZE + ENTRY_SIZE * layout.records.len() as u64;
    let mut buf = vec![0u8; CHUNK];
    let mut digests = Vec::with_capacity(layout.records.len());
    for r in &layout.records {
        zeros(out, r.offset as u64 - written)?;
        source.seek(SeekFrom::Start(r.source_offset as u64))?;
        let mut left = r.size as u64;
        let mut h = Sha256::new();
        while left > 0 {
            let k = left.min(CHUNK as u64) as usize;
            source.read_exact(&mut buf[..k])?;
            h.update(&buf[..k]);
            out.write_all(&buf[..k])?;
            left -= k as u64;
        }
        digests.push(h.finalize().into());
        let end = r.offset as u64 + r.size as u64;
        zeros(out, align4(end) - end)?;
        written = align4(end);
        if !progress(written, layout.total_size) {
            return Err(PakError::Cancelled);
        }
    }
    debug_assert_eq!(written, layout.total_size);
    Ok(digests)
}

#[derive(Clone, Debug)]
pub struct PakHeader {
    pub build_id: String,
    pub rom_sha1: [u8; 20],
    pub records: Vec<(u32, u32, u32)>,
}

/// Strictly read a pack's header and index and check every padding byte and
/// payload placement, streaming (bounded memory). Returns payload digests.
pub fn read_verify<R: Read + Seek>(r: &mut R, length: u64) -> Result<(PakHeader, PayloadDigests), PakError> {
    r.seek(SeekFrom::Start(0))?;
    let mut head = [0u8; HEADER_SIZE as usize];
    r.read_exact(&mut head).map_err(|_| invalid("Truncated pak header"))?;
    if &head[0..8] != MAGIC {
        return Err(invalid("Invalid pak magic"));
    }
    let version = u32::from_le_bytes(head[8..12].try_into().unwrap());
    if version != VERSION {
        return Err(invalid(format!("Unsupported pak format version: {version}")));
    }
    let raw_id = &head[12..44];
    let nul = raw_id.iter().position(|&b| b == 0).unwrap_or(BUILD_ID_BYTES);
    if nul == 0 || raw_id[nul..].iter().any(|&b| b != 0) {
        return Err(invalid("Invalid build ID padding"));
    }
    let build_id = std::str::from_utf8(&raw_id[..nul]).map_err(|_| invalid("Invalid build ID UTF-8"))?.to_string();
    let rom_sha1: [u8; 20] = head[44..64].try_into().unwrap();
    let count = u32::from_le_bytes(head[64..68].try_into().unwrap()) as u64;
    let table_end = HEADER_SIZE + count * ENTRY_SIZE;
    if table_end > length {
        return Err(invalid("Truncated pak index"));
    }
    let mut index = vec![0u8; (count * ENTRY_SIZE) as usize];
    r.read_exact(&mut index)?;
    let mut cursor = align4(table_end);
    check_zero(r, table_end, cursor, "Invalid pak index padding")?;
    let mut records = Vec::with_capacity(count as usize);
    let mut prev: Option<u32> = None;
    for c in index.chunks_exact(12) {
        let id = u32::from_le_bytes(c[0..4].try_into().unwrap());
        let off = u32::from_le_bytes(c[4..8].try_into().unwrap());
        let size = u32::from_le_bytes(c[8..12].try_into().unwrap());
        if prev.is_some_and(|p| id <= p) {
            return Err(invalid("Pak file IDs must be unique and sorted"));
        }
        if off as u64 != cursor {
            return Err(invalid(format!("Invalid or overlapping offset for file ID {id}")));
        }
        let end = off as u64 + size as u64;
        if end > length {
            return Err(invalid(format!("Out-of-range offset or size for file ID {id}")));
        }
        records.push((id, off, size));
        cursor = align4(end);
        prev = Some(id);
    }
    if cursor != length {
        return Err(invalid("Unexpected trailing pak data or truncated payload"));
    }
    let mut digests = Vec::with_capacity(records.len());
    let mut buf = vec![0u8; CHUNK];
    for &(_, off, size) in &records {
        r.seek(SeekFrom::Start(off as u64))?;
        let mut h = Sha256::new();
        let mut left = size as u64;
        while left > 0 {
            let k = left.min(CHUNK as u64) as usize;
            r.read_exact(&mut buf[..k])?;
            h.update(&buf[..k]);
            left -= k as u64;
        }
        digests.push(h.finalize().into());
        let end = off as u64 + size as u64;
        check_zero(r, end, align4(end), "Invalid payload padding")?;
    }
    Ok((PakHeader { build_id, rom_sha1, records }, digests))
}

fn check_zero<R: Read + Seek>(r: &mut R, from: u64, to: u64, msg: &str) -> Result<(), PakError> {
    if to == from {
        return Ok(());
    }
    r.seek(SeekFrom::Start(from))?;
    let mut b = [0u8; 4];
    r.read_exact(&mut b[..(to - from) as usize])?;
    if b.iter().any(|&x| x != 0) {
        return Err(invalid(msg));
    }
    Ok(())
}

/// `manifest.json`, byte-identical to Python's
/// `json.dumps({"rom_sha1": ..., "files": [...]}, indent=2) + "\n"`.
pub fn manifest_json(rom_sha1_hex: &str, entries: &[FileEntry]) -> String {
    let mut sorted: Vec<&FileEntry> = entries.iter().collect();
    sorted.sort_by_key(|e| e.id);
    let mut s = String::with_capacity(64 + sorted.len() * 80);
    s.push_str("{\n  \"rom_sha1\": ");
    json_str(&mut s, rom_sha1_hex);
    if sorted.is_empty() {
        s.push_str(",\n  \"files\": []\n}\n");
        return s;
    }
    s.push_str(",\n  \"files\": [\n");
    for (i, e) in sorted.iter().enumerate() {
        s.push_str("    {\n      \"id\": ");
        s.push_str(&e.id.to_string());
        s.push_str(",\n      \"path\": ");
        json_str(&mut s, &e.path);
        s.push_str(",\n      \"size\": ");
        s.push_str(&e.size.to_string());
        s.push_str("\n    }");
        if i + 1 < sorted.len() {
            s.push(',');
        }
        s.push('\n');
    }
    s.push_str("  ]\n}\n");
    s
}

/// Python json (ensure_ascii=True) string escaping.
fn json_str(out: &mut String, v: &str) {
    out.push('"');
    for c in v.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7E => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", u));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn entry(id: u32, offset: u32, size: u32) -> FileEntry {
        FileEntry { id, path: format!("f{id}"), offset, size, overlay: false }
    }

    #[test]
    fn layout_and_roundtrip() {
        // A synthetic "ROM": bytes 0..64 with known content.
        let rom: Vec<u8> = (0u8..64).collect();
        // Out of order, a zero-length record and odd sizes.
        let entries = vec![entry(5, 10, 3), entry(0, 0, 5), entry(2, 20, 0), entry(3, 30, 8)];
        let layout = plan(&entries).unwrap();
        let ids: Vec<u32> = layout.records.iter().map(|r| r.id).collect();
        assert_eq!(ids, [0, 2, 3, 5]);
        // header 68 + 4*12 = 116 -> aligned 116
        assert_eq!(layout.records[0].offset, 116);
        assert_eq!(layout.records[1].offset, 124); // 116+5 -> 121 -> 124
        assert_eq!(layout.records[2].offset, 124); // zero-length keeps cursor
        assert_eq!(layout.records[3].offset, 132);
        assert_eq!(layout.total_size, 136);

        let mut out = Vec::new();
        let sha = [7u8; 20];
        let d = write(&mut Cursor::new(&rom), &layout, "heartgold-nitrofs-1", &sha, &mut out, &mut |_, _| true).unwrap();
        assert_eq!(out.len() as u64, layout.total_size);
        assert_eq!(&out[116..121], &rom[0..5]);
        assert_eq!(&out[121..124], &[0, 0, 0]);
        let (h, d2) = read_verify(&mut Cursor::new(&out), out.len() as u64).unwrap();
        assert_eq!(h.build_id, "heartgold-nitrofs-1");
        assert_eq!(h.rom_sha1, sha);
        assert_eq!(d, d2);

        // Corrupt a padding byte.
        let mut bad = out.clone();
        bad[122] = 1;
        assert!(read_verify(&mut Cursor::new(&bad), bad.len() as u64).is_err());
        // Trailing data.
        let mut bad = out.clone();
        bad.extend([0, 0, 0, 0]);
        assert!(read_verify(&mut Cursor::new(&bad), bad.len() as u64).is_err());
    }

    #[test]
    fn rejects_overflow_and_duplicates() {
        assert!(plan(&[entry(1, 0, 1), entry(1, 0, 1)]).is_err());
        assert!(plan(&[entry(0, 0, u32::MAX - 10)]).is_err());
        assert!(build_id_bytes("").is_err());
        assert!(build_id_bytes(&"x".repeat(33)).is_err());
    }

    #[test]
    fn manifest_matches_python_shape() {
        let m = manifest_json("ab", &[entry(1, 0, 2), entry(0, 0, 3)]);
        assert_eq!(
            m,
            "{\n  \"rom_sha1\": \"ab\",\n  \"files\": [\n    {\n      \"id\": 0,\n      \"path\": \"f0\",\n      \"size\": 3\n    },\n    {\n      \"id\": 1,\n      \"path\": \"f1\",\n      \"size\": 2\n    }\n  ]\n}\n"
        );
        assert_eq!(manifest_json("ab", &[]), "{\n  \"rom_sha1\": \"ab\",\n  \"files\": []\n}\n");
    }
}
