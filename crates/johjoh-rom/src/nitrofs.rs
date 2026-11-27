//! FNT/FAT/overlay traversal with the two ports' naming policies (docs/03).
//!
//! Mirrors kohjoh `tools/rompack/extract_rom.py` (every FAT entry) and sinjoh
//! `builder/extract_rom.py` (FNT-named files only). Both reject the same
//! malformed structures; this parser applies the stricter of the two checks
//! to both policies.

use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Seek};

use johjoh_profiles::NitroFsPolicy;

use crate::header::{NdsHeader, HEADER_SIZE};
use crate::{read_bounded, u16le, u32le, RomError};

pub const MAX_DIRECTORY_DEPTH: usize = 64;
const OVERLAY_ENTRY_SIZE: u32 = 32;
const OVERLAY_ENTRY_USIZE: usize = OVERLAY_ENTRY_SIZE as usize;
/// Policy cap on FAT entries (the real games have ~600..~1000).
pub const MAX_FAT_ENTRIES: u32 = 65_536;
pub const MANIFEST_NAME: &str = "manifest.json";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileEntry {
    pub id: u32,
    pub path: String,
    pub offset: u32,
    pub size: u32,
    pub overlay: bool,
}

#[derive(Clone, Debug)]
pub struct Overlay {
    pub id: u32,
    pub file_id: u32,
    pub ram_size: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub files: usize,
    pub overlays: usize,
    pub unnamed: usize,
    pub bytes: u64,
}

#[derive(Clone, Debug)]
pub struct NitroFs {
    /// Records to pack, sorted by FAT ID.
    pub entries: Vec<FileEntry>,
    /// Every FNT-named file (path -> FAT ID), regardless of policy.
    pub named: BTreeMap<String, u32>,
    /// Every FAT extent (start, end), by ID.
    pub fat: Vec<(u32, u32)>,
}

impl NitroFs {
    pub fn summary(&self) -> Summary {
        Summary {
            files: self.entries.len(),
            overlays: self.entries.iter().filter(|e| e.overlay).count(),
            unnamed: self.entries.iter().filter(|e| e.path.starts_with("unnamed/")).count(),
            bytes: self.entries.iter().map(|e| e.size as u64).sum(),
        }
    }

    /// FAT extent of a named file.
    pub fn lookup(&self, path: &str) -> Option<(u32, u32, u32)> {
        let id = *self.named.get(path)?;
        let (s, e) = *self.fat.get(id as usize)?;
        Some((id, s, e - s))
    }
}

fn safe_name(raw: &[u8], where_: &str) -> Result<String, RomError> {
    let bad = |m: String| RomError::Malformed(format!("{where_}: {m}"));
    if !raw.is_ascii() {
        return Err(bad("a file name is not ASCII".into()));
    }
    let name = std::str::from_utf8(raw).expect("ascii");
    if name.is_empty() {
        return Err(bad("an empty file name".into()));
    }
    if name == "." || name == ".." {
        return Err(bad(format!("unsafe file name {name:?}")));
    }
    if name.contains(['/', '\\', ':']) {
        return Err(bad(format!("unsafe file name {name:?} (a path separator)")));
    }
    if name.bytes().any(|c| c < 0x20 || c == 0x7F) {
        return Err(bad("a file name contains a control character".into()));
    }
    Ok(name.to_string())
}

/// Python's str.casefold() equals ASCII lowercase for the ASCII names allowed.
fn fold(s: &str) -> String {
    s.to_ascii_lowercase()
}

struct FntWalk<'a> {
    fnt: &'a [u8],
    dir_count: u16,
    fat_count: u32,
    visited: HashSet<u16>,
    files: BTreeMap<u32, String>,
    cases: HashSet<String>,
}

impl FntWalk<'_> {
    fn walk(&mut self, directory: u16, prefix: &mut Vec<String>, depth: usize) -> Result<(), RomError> {
        if depth > MAX_DIRECTORY_DEPTH {
            return Err(RomError::malformed("the FNT tree is deeper than any real NitroFS"));
        }
        let index = directory.wrapping_sub(0xF000);
        if directory < 0xF000 || index >= self.dir_count {
            return Err(RomError::malformed(format!(
                "the FNT references directory {directory:#06x}, outside its {}-entry directory table",
                self.dir_count
            )));
        }
        if !self.visited.insert(directory) {
            return Err(RomError::malformed("Invalid or cyclic FNT directory"));
        }
        let fnt = self.fnt;
        let base = index as usize * 8;
        let mut off = u32le(fnt, base) as usize;
        let mut file_id = u16le(fnt, base + 4) as u32;
        if off >= fnt.len() {
            return Err(RomError::malformed("Invalid FNT subtable offset"));
        }
        let where_ = if prefix.is_empty() { "the FNT root".to_string() } else { prefix.join("/") };
        loop {
            if off >= fnt.len() {
                return Err(RomError::malformed(format!("{where_}: Unterminated FNT subtable")));
            }
            let kind = fnt[off];
            off += 1;
            if kind == 0 {
                break;
            }
            let len = (kind & 0x7F) as usize;
            if len == 0 || off + len > fnt.len() {
                return Err(RomError::malformed(format!("{where_}: Invalid FNT name")));
            }
            let name = safe_name(&fnt[off..off + len], &where_)?;
            off += len;
            if kind & 0x80 != 0 {
                if off + 2 > fnt.len() {
                    return Err(RomError::malformed(format!("{where_}: Truncated FNT directory reference")));
                }
                let child = u16le(fnt, off);
                off += 2;
                prefix.push(name);
                self.walk(child, prefix, depth + 1)?;
                prefix.pop();
            } else {
                if file_id >= self.fat_count {
                    return Err(RomError::malformed(format!(
                        "{where_}: file ID {file_id} is past the FAT's {} entries",
                        self.fat_count
                    )));
                }
                if self.files.contains_key(&file_id) {
                    return Err(RomError::malformed(format!("Invalid or duplicate file ID {file_id}")));
                }
                let mut path = prefix.join("/");
                if !path.is_empty() {
                    path.push('/');
                }
                path.push_str(&name);
                if !self.cases.insert(fold(&path)) {
                    return Err(RomError::malformed(format!("Duplicate FNT path (ignoring case): {path:?}")));
                }
                self.files.insert(file_id, path);
                file_id += 1;
            }
        }
        Ok(())
    }
}

fn table_bounds(t: crate::header::Table, name: &str, length: u64) -> Result<(u64, u64), RomError> {
    if t.size == 0 {
        return Err(RomError::malformed(format!("the header has an empty {name} table")));
    }
    if (t.offset as usize) < HEADER_SIZE {
        return Err(RomError::malformed(format!(
            "the header's {name} table starts at {:#x}, inside the cartridge header",
            t.offset
        )));
    }
    if t.offset as u64 + t.size as u64 > length {
        return Err(RomError::malformed(format!(
            "the header's {name} table ({:#x}, {} bytes) runs past the end of the {length}-byte image (a trimmed dump?)",
            t.offset, t.size
        )));
    }
    Ok((t.offset as u64, t.size as u64))
}

pub fn parse_overlays<R: Read + Seek>(r: &mut R, header: &NdsHeader, length: u64) -> Result<Vec<Overlay>, RomError> {
    let t = header.arm9_overlays();
    if t.size == 0 {
        return Ok(Vec::new());
    }
    if (t.offset as usize) < HEADER_SIZE || t.offset as u64 + t.size as u64 > length {
        return Err(RomError::malformed(format!(
            "the header's overlay table ({:#x}, {} bytes) lies outside the image; the header is damaged or was modified",
            t.offset, t.size
        )));
    }
    if !t.size.is_multiple_of(OVERLAY_ENTRY_SIZE) {
        return Err(RomError::malformed(format!(
            "the overlay table is {} bytes, not a multiple of {OVERLAY_ENTRY_SIZE}",
            t.size
        )));
    }
    let raw = read_bounded(r, t.offset as u64, t.size as u64, length)?;
    let mut ids = HashSet::new();
    let mut files = HashSet::new();
    let mut out = Vec::new();
    for e in raw.as_chunks::<OVERLAY_ENTRY_USIZE>().0 {
        let ov = Overlay { id: u32le(e, 0), ram_size: u32le(e, 8), file_id: u32le(e, 24) };
        if !ids.insert(ov.id) {
            return Err(RomError::malformed(format!("duplicate overlay ID {}", ov.id)));
        }
        if !files.insert(ov.file_id) {
            return Err(RomError::malformed(format!("duplicate overlay file ID {}", ov.file_id)));
        }
        out.push(ov);
    }
    Ok(out)
}

/// Parse the NitroFS tables and produce the records the given policy packs.
pub fn parse<R: Read + Seek>(r: &mut R, header: &NdsHeader, length: u64, policy: NitroFsPolicy) -> Result<NitroFs, RomError> {
    let (fnt_off, fnt_size) = table_bounds(header.fnt(), "FNT", length)?;
    let (fat_off, fat_size) = table_bounds(header.fat(), "FAT", length)?;
    if fat_size % 8 != 0 {
        return Err(RomError::malformed(format!("the FAT is {fat_size} bytes, not a multiple of 8")));
    }
    let count = (fat_size / 8) as u32;
    if count == 0 {
        return Err(RomError::malformed("the FAT has no entries"));
    }
    if count > MAX_FAT_ENTRIES {
        return Err(RomError::malformed(format!("the FAT has {count} entries, more than any supported game")));
    }

    let fnt = read_bounded(r, fnt_off, fnt_size, length)?;
    if fnt.len() < 8 {
        return Err(RomError::malformed("Truncated FNT root"));
    }
    let dir_count = u16le(&fnt, 6);
    if dir_count == 0 || dir_count as usize * 8 > fnt.len() {
        return Err(RomError::malformed(format!(
            "the FNT declares {dir_count} directories, which does not fit its directory table; the FNT is damaged"
        )));
    }
    let mut walk = FntWalk {
        fnt: &fnt,
        dir_count,
        fat_count: count,
        visited: HashSet::new(),
        files: BTreeMap::new(),
        cases: HashSet::new(),
    };
    walk.walk(0xF000, &mut Vec::new(), 0)?;
    let FntWalk { mut files, mut cases, .. } = walk;
    let named: BTreeMap<String, u32> = files.iter().map(|(id, p)| (p.clone(), *id)).collect();

    let fat_raw = read_bounded(r, fat_off, fat_size, length)?;
    let mut fat = Vec::with_capacity(count as usize);
    for id in 0..count {
        let start = u32le(&fat_raw, id as usize * 8);
        let end = u32le(&fat_raw, id as usize * 8 + 4);
        if end < start {
            return Err(RomError::malformed(format!(
                "FAT entry {id} ends ({end:#x}) before it starts ({start:#x})"
            )));
        }
        if end as u64 > length {
            return Err(RomError::malformed(format!(
                "FAT entry {id} ends at {end:#x}, past the end of the {length}-byte image (a trimmed dump?)"
            )));
        }
        if end > start && (start as usize) < HEADER_SIZE {
            return Err(RomError::malformed(format!(
                "FAT entry {id} starts at {start:#x}, inside the cartridge header; the FAT is damaged"
            )));
        }
        fat.push((start, end));
    }

    let mut overlay_ids = HashSet::new();
    if policy == NitroFsPolicy::AllFatEntries {
        for ov in parse_overlays(r, header, length)? {
            if ov.file_id >= count {
                return Err(RomError::malformed(format!(
                    "overlay {} uses file ID {}, past the FAT's {count} entries",
                    ov.id, ov.file_id
                )));
            }
            if ov.ram_size == 0 {
                return Err(RomError::malformed(format!("overlay {} has no RAM size", ov.id)));
            }
            overlay_ids.insert(ov.file_id);
            if let std::collections::btree_map::Entry::Vacant(entry) = files.entry(ov.file_id) {
                let path = format!("overlay/overlay_{:04}.bin", ov.id);
                if !cases.insert(fold(&path)) {
                    return Err(RomError::malformed(format!("Duplicate overlay path: {path:?}")));
                }
                entry.insert(path);
            }
        }
        for id in 0..count {
            if let std::collections::btree_map::Entry::Vacant(entry) = files.entry(id) {
                let path = format!("unnamed/file_{id:04}.bin");
                if !cases.insert(fold(&path)) {
                    return Err(RomError::malformed(format!(
                        "cannot name unnamed FAT entry {id}: {path:?} already exists in the image"
                    )));
                }
                entry.insert(path);
            }
        }
    }
    if files.values().any(|p| fold(p) == MANIFEST_NAME) {
        return Err(RomError::malformed(
            "a ROM file is named manifest.json and would collide with the manifest; refusing",
        ));
    }

    let entries = files
        .into_iter()
        .map(|(id, path)| {
            let (start, end) = fat[id as usize];
            FileEntry { id, path, offset: start, size: end - start, overlay: overlay_ids.contains(&id) }
        })
        .collect();
    Ok(NitroFs { entries, named, fat })
}

/// Read one named file (bounded) from the ROM.
pub fn read_file<R: Read + Seek>(r: &mut R, fs: &NitroFs, path: &str, length: u64) -> Result<Vec<u8>, RomError> {
    let (_, start, size) = fs
        .lookup(path)
        .ok_or_else(|| RomError::malformed(format!("the ROM has no file {path:?}")))?;
    read_bounded(r, start as u64, size as u64, length)
}
