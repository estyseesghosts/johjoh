//! Read-only access to user-owned NDS ROM images.
//!
//! Every table offset and size is untrusted: arithmetic is checked and every
//! read is bounded (docs/02 "Security and performance interfaces").

pub mod crc;
pub mod header;
pub mod narc;
pub mod nitrofs;
pub mod verify;

pub use header::NdsHeader;
pub use nitrofs::{FileEntry, NitroFs};
pub use verify::{inspect, Progress, VerifiedRom};

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum RomError {
    #[error("cannot read {path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("I/O error: {0}")]
    Read(#[from] std::io::Error),
    #[error("{0}")]
    Unsupported(String),
    #[error("{0}")]
    Malformed(String),
    #[error("cancelled")]
    Cancelled,
}

impl RomError {
    pub fn malformed(msg: impl Into<String>) -> Self {
        RomError::Malformed(msg.into())
    }
}

/// Largest single structure read into memory from a ROM (FNT, FAT, a NARC).
pub const MAX_TABLE_BYTES: u64 = 16 << 20;

/// Read `len` bytes at `offset`, refusing anything past `limit` (file length)
/// or larger than [`MAX_TABLE_BYTES`].
pub fn read_bounded<R: Read + Seek>(r: &mut R, offset: u64, len: u64, limit: u64) -> Result<Vec<u8>, RomError> {
    let end = offset
        .checked_add(len)
        .ok_or_else(|| RomError::malformed("an offset overflows"))?;
    if end > limit {
        return Err(RomError::malformed(format!(
            "a {len}-byte read at {offset:#x} runs past the end of the {limit}-byte image (a trimmed dump?)"
        )));
    }
    if len > MAX_TABLE_BYTES {
        return Err(RomError::malformed(format!("a {len}-byte table is larger than any real one")));
    }
    r.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; len as usize];
    r.read_exact(&mut buf)?;
    Ok(buf)
}

pub(crate) fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

pub(crate) fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// Open a ROM read-only.
pub fn open(path: &std::path::Path) -> Result<File, RomError> {
    File::open(path).map_err(|source| RomError::Io { path: path.to_path_buf(), source })
}
