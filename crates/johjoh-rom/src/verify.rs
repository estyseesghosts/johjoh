//! Positive identification of a supported ROM (docs/03 "Read plan").
//!
//! Header checks come first so a wrong file gets a precise reason; the
//! streaming SHA-1 against the allowlist is authoritative.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use johjoh_profiles::{Game, GameProfile, RomIdentity};
use sha1::{Digest, Sha1};

use crate::header::{NdsHeader, HEADER_SIZE};
use crate::RomError;

/// Progress sink for long reads. Return `false` to cancel.
pub trait Progress {
    fn advance(&mut self, done: u64, total: u64) -> bool;
}

impl Progress for () {
    fn advance(&mut self, _: u64, _: u64) -> bool {
        true
    }
}

impl<F: FnMut(u64, u64) -> bool> Progress for F {
    fn advance(&mut self, done: u64, total: u64) -> bool {
        self(done, total)
    }
}

#[derive(Clone, Debug)]
pub struct VerifiedRom {
    pub path: PathBuf,
    pub game: Game,
    pub profile: &'static GameProfile,
    pub identity: &'static RomIdentity,
    pub sha1: [u8; 20],
    pub length: u64,
    pub header: NdsHeader,
    /// Modification time when verified; re-checked before committing outputs.
    pub modified: Option<std::time::SystemTime>,
}

impl VerifiedRom {
    pub fn sha1_hex(&self) -> String {
        hex::encode(self.sha1)
    }

    /// Short digest for logs: first and last 8 hex characters (docs/09).
    pub fn sha1_short(&self) -> String {
        let h = self.sha1_hex();
        format!("{}…{}", &h[..8], &h[32..])
    }

    pub fn open(&self) -> Result<File, RomError> {
        crate::open(&self.path)
    }

    /// Fail if the file changed size or timestamp since verification.
    pub fn check_unchanged(&self) -> Result<(), RomError> {
        let meta = std::fs::metadata(&self.path).map_err(|source| RomError::Io { path: self.path.clone(), source })?;
        if meta.len() != self.length || meta.modified().ok() != self.modified {
            return Err(RomError::Unsupported(
                "the ROM file changed while it was being packaged; nothing was written".into(),
            ));
        }
        Ok(())
    }
}

/// Header-only identification, without hashing. Used for quick UI feedback
/// before the hash completes; never sufficient on its own.
pub fn peek_header(path: &Path) -> Result<(NdsHeader, u64), RomError> {
    let mut f = crate::open(path)?;
    let length = f.metadata()?.len();
    let mut buf = vec![0u8; HEADER_SIZE.min(length as usize)];
    f.read_exact(&mut buf)?;
    Ok((NdsHeader::parse(&buf)?, length))
}

fn size_text(size: u64) -> String {
    if size.is_multiple_of(1 << 20) {
        format!("{} MiB", size >> 20)
    } else if size.is_multiple_of(1 << 10) {
        format!("{} KiB", size >> 10)
    } else {
        format!("{size}-byte")
    }
}

/// Structural header checks for an edition with strict expectations.
fn check_header(profile: &GameProfile, header: &NdsHeader, length: u64) -> Result<(), RomError> {
    let Some(exp) = profile.header else { return Ok(()) };
    if header.unit_code() != 0 {
        return Err(RomError::Unsupported(format!(
            "the cartridge's unit code is {} (a DSi-enhanced or development image); supported dumps are ordinary NDS cartridges",
            header.unit_code()
        )));
    }
    if header.device_size() != exp.device_size {
        let declared = 1u64.checked_shl(17 + header.device_size() as u32).unwrap_or(0);
        return Err(RomError::Unsupported(format!(
            "the header declares a {} cartridge (device size {:#04x}), not the {} of a retail cartridge; this is a trimmed, overdumped or modified image",
            size_text(declared),
            header.device_size(),
            size_text(exp.file_size)
        )));
    }
    if length != exp.file_size {
        let hint = if length < exp.file_size {
            "shorter than the cartridge (a trimmed dump: the header is intact but the data was cut)"
        } else {
            "longer than the cartridge (an overdump or padding after the cartridge image)"
        };
        return Err(RomError::Unsupported(format!("the file is {length} bytes, {hint}")));
    }
    Ok(())
}

fn check_tables(header: &NdsHeader, length: u64) -> Result<(), RomError> {
    for (name, t) in [("FNT", header.fnt()), ("FAT", header.fat())] {
        let end = t.offset as u64 + t.size as u64;
        if t.size == 0 || (t.offset as usize) < HEADER_SIZE || end > length {
            return Err(RomError::Malformed(format!(
                "the header's {name} table ({:#x}, {} bytes) lies outside the image; the header is damaged or was modified",
                t.offset, t.size
            )));
        }
    }
    Ok(())
}

pub fn supported_list() -> String {
    let mut s = String::from("Supported versions (clean, unmodified dumps):");
    for g in Game::ALL {
        for r in g.profile().roms {
            s.push_str(&format!("\n  {}: {}", r.label, r.sha1_hex));
        }
    }
    s
}

/// Stream a SHA-1 of the whole file in 1 MiB chunks.
pub fn sha1_stream<R: Read + Seek>(r: &mut R, length: u64, progress: &mut dyn Progress) -> Result<[u8; 20], RomError> {
    r.seek(SeekFrom::Start(0))?;
    let mut h = Sha1::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        done += n as u64;
        if !progress.advance(done, length) {
            return Err(RomError::Cancelled);
        }
    }
    if done != length {
        return Err(RomError::Unsupported("the ROM file changed size while it was being read".into()));
    }
    Ok(h.finalize().into())
}

/// Verify a ROM: header sanity, edition-specific checks, then the hash.
pub fn inspect(path: &Path, progress: &mut dyn Progress) -> Result<VerifiedRom, RomError> {
    let mut f = crate::open(path)?;
    let meta = f.metadata()?;
    if !meta.is_file() {
        return Err(RomError::Unsupported(format!("{} is not a file", path.display())));
    }
    let length = meta.len();
    if length < HEADER_SIZE as u64 {
        return Err(RomError::Unsupported(format!("the file is {length} bytes, too short to be a DS ROM")));
    }
    let mut buf = vec![0u8; HEADER_SIZE];
    f.read_exact(&mut buf)?;
    let header = NdsHeader::parse(&buf)?;

    // Pre-hash: an edition whose header we know strictly.
    let code = header.game_code();
    let by_code = Game::ALL
        .iter()
        .map(|g| g.profile())
        .find(|p| p.header.is_some_and(|h| Some(h.game_code) == code.as_deref()));
    if let Some(p) = by_code {
        check_header(p, &header, length)?;
    }
    check_tables(&header, length)?;
    if header.computed_header_crc() != header.stored_header_crc() {
        return Err(RomError::Unsupported(
            "the cartridge header's checksum does not match; the header was modified or the dump is damaged".into(),
        ));
    }

    let sha1 = sha1_stream(&mut f, length, progress)?;
    let digest = hex::encode(sha1);
    let Some((profile, identity)) = johjoh_profiles::identify_sha1(&digest) else {
        let what = match code.as_deref() {
            Some(c) => format!("game code {c}"),
            None => "no readable game code".into(),
        };
        return Err(RomError::Unsupported(format!(
            "SHA-1 {digest} ({what}) is not a supported clean dump. It may be patched, trimmed, another region or revision, or a bad dump; re-dump your own cartridge and do not apply patches or trims.\n{}",
            supported_list()
        )));
    };
    // The data is a supported dump: make sure its header agrees.
    if let Some(exp) = profile.header {
        if code.as_deref() != Some(exp.game_code) {
            return Err(RomError::Unsupported(format!(
                "the file's data is {}, but its header says otherwise; the header was modified",
                identity.label
            )));
        }
    }
    Ok(VerifiedRom {
        path: path.to_path_buf(),
        game: profile.game,
        profile,
        identity,
        sha1,
        length,
        header,
        modified: meta.modified().ok(),
    })
}
