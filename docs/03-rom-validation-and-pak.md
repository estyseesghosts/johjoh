# ROM verification, NitroFS traversal, overlays, and PLATPAK v1 writer

## Supported inputs, fixed baseline

| Game | Region / revision | NDS game code | SHA-1 (lowercase) |
|---|---|---|---|
| HeartGold | USA | `IPKE` | `4fcded0e2713dc03929845de631d0932ea2b5a37` |
| SoulSilver | USA | `IPGE` | `f8dc38ea20c17541a43b58c5e6d18c1732c7e582` |
| Platinum | USA Rev 1 | derive from verified dump/header; do not invent | `0862ec35b24de5c7e2dcb88c9eea0873110d755c` |
| Platinum | USA Rev 0 | derive from verified dump/header; do not invent | `ce81046eda7d232513069519cb2085349896dec7` |

The hashes are from the current `verify_rom.py` sources. Do not treat hash alone as sufficient for safe file accesses: validate file size, header, game code, banner bounds, FAT/FNT/overlay-table sizes and offsets before walking content. Prefer streaming SHA-1 over loading the ROM in memory. ROM SHA-1 here is compatibility identity, **not** a security signature. Validate the bundled executable components with SHA-256 and release signatures separately.

## Read plan

1. Inspect file length and first 0x200 bytes; reject truncated/wrong-format input.
2. Check the game code, NDS unit type, header fields and expected declared cartridge size according to the applicable version-specific profile.
3. Validate header CRC, Nintendo logo CRC as appropriate; do not alter ROM or attempt to fix CRCs.
4. Hash the file and require exact match to a supported digest. Report known game/revision and clear next steps for unsupported files.
5. Parse FNT/FAT and overlay tables with checked unsigned arithmetic, capped count/depth and bounds checks. Preserve all FAT entries, including unnamed ones.
6. Build `Vec<SourceEntry>{ id:u32, rom_offset:u64, size:u64, optional_path }`, sorted by **numeric FAT ID** and checked for unique IDs.
7. Stream the already-opened, identity-checked ROM directly to the `.pak` writer in a temp output. Avoid full extracted file trees in the normal path.
8. Generate the same optional `.manifest.json` as the current tool, including path, ID, size and source ROM SHA-1. Validate parity separately from `.pak` parity.
9. Reopen `.pak`, compare header and index to calculated layout, verify each payload hash/byte span against source, and only then stage.

## Special case: HGSS overlay and unnamed FAT entries

Kohjoh's extractor explicitly documents 129 ARM9 overlays whose FAT IDs `0..128` are not in the FNT. They must be kept and named in the manifest `overlay/overlay_NNNN.bin` based on the ARM9 overlay table (not guessed from array order). The remaining anonymous FAT entries must be retained and given stable `unnamed/file_NNNN.bin` names. Build IDs and FAT IDs are the load-time contract. If an overlay's RAM size/ID/file ID or bounds are invalid, reject the ROM; never skip a suspicious entry.

Platinum's existing extractor has its own FNT/FAT logic. Compare the parsed complete ID set and output order against its current `builder/pack.py`. Do not blindly substitute Kohjoh-specific overlay conventions for Platinum without confirming parity. The goal is one Rust parser with version-specific path naming as data-driven adapters.

## Exact writer contract

```text
start offset  bytes  meaning
0x0000        8      b"PLATPAK\0"
0x0008        4      1 as LE u32
0x000C        32     UTF-8 build_id NUL-padded to 32 bytes
0x002C        20     raw binary source ROM SHA-1
0x0040        4      number of file records as LE u32
0x0044        n*12   for each ID: file_id, absolute_offset, file_len (LE u32)
aligned 4     ...    each payload as raw ROM slice, padded to 4-byte boundary
```

Exact offsets are derived with `align4(68 + 12 * n)` and `align4(previous_end)` in u64 arithmetic, requiring the final offset/size to fit supported u32 fields. Do not use `usize` as the persisted representation. Before writing, precompute a full index and refuse overflows. Preserve zero-sized records if the existing oracle does so; check current scripts for exact behavior.

The present Python packers use the same magic and struct layout but differ in default build ID. Rust must be tested **against the respective source oracle**, not against an invented generic specification alone.

## Host-side pseudocode

```rust
fn make_pak(rom: &mut File, profile: &GameProfile, entries: &[SourceEntry], out: &Path) -> Result<()> {
    let planned = plan_offsets(entries)?; // sorted, checked, aligned
    let mut f = BufWriter::new(create_new_temp_file(out)?);
    write_header(&mut f, profile.pack_build_id, profile.rom_sha1, entries.len())?;
    for rec in &planned { write_entry_le(&mut f, rec)?; }
    pad_to(&mut f, planned.first_data_offset)?;
    for rec in &planned {
        pad_to(&mut f, rec.offset)?;
        rom.seek(SeekFrom::Start(rec.source_rom_offset))?;
        copy_exact_bounded(rom, &mut f, rec.size, 1024 * 1024)?;
        pad_to(&mut f, align4(rec.offset + rec.size))?;
    }
    f.flush()?;
    f.get_ref().sync_all()?;
    validate_pak(out)?;
    Ok(())
}
```

Rust code above illustrates desired behavior, not compilable API. Use read-only source handles, atomic destination policy, and cancellation at copy-loop boundaries. Guard against the source ROM changing during processing: reopen/recheck metadata or hold a file handle and rehash on completion when local storage semantics permit.

## Negative cases and rules

- Reject arbitrary modified/trimmed/other-region ROMs until a version-specific profile, golden tests and ports' build IDs are added.
- No auto-correction, no patch application, no ROM download, no network checksum verification.
- Output outside the input folder by default. Refuse output whose resolved path aliases/overwrites source ROM.
- Reject absurd FNT depth, name collisions, `..`, separators embedded in FNT names, malformed FAT extents, counts beyond policy, invalid overlay IDs and overlapping ROM metadata.
- Other benign repeated/overlapping file data ranges require checking against current verified ROM behavior before banning; don't invent compatibility failures.
- Keep source game assets private even when `--keep-intermediates` is requested; mark the intermediate directory clearly and never include it in bug reports by default.

## Parity test matrix

- Four supported hashes × Python oracle: exact PAK SHA-256, header, sorted file records, payload offsets, payload bytes, output size and manifest fields.
- Synthetic FAT with zero-length record, anonymous records, sparse IDs, 129 overlay-like records, invalid NARC bounds, 0xFFFF_FFFF arithmetic and cycles in FNT; verify reject vs accept precisely.
- Roundtrip game loaders (Kohjoh/Sinjoh): read random IDs, first/last file, title NARC IDs and overlays; verify no unexpected ID remap.
- Memory footprint remains bounded independently of ROM size; benchmark spinning HDD/SD and SSD without keeping 128 MiB in RAM.

## References

- Kohjoh `tools/rompack/verify_rom.py`, `extract_rom.py`, `pack.py` at baseline SHA (see `01`).
- Sinjoh `builder/verify_rom.py`, `extract_rom.py`, `pack.py` at baseline SHA.
- https://dsibrew.org/wiki/NDS_Format
- https://reverseengineering.wiki/index.php/Format:Nintendo_DS_ROM_image_(NDS)
