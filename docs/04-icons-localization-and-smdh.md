# Original NDS icon, publisher metadata, localization, and SMDH generation

## Data sources (no downloadable Nintendo assets)

Read the NDS icon/title banner at the little-endian u32 stored at ROM header `0x68`. For ordinary NDS banners, the icon is a 32×32 4bpp tiled image with a 16-entry BGR555 palette; the banner also contains localized UTF-16 titles. Banner versions determine lengths and language availability. Validate the version and CRCs before decoding. Standard banners commonly occupy `0x840` bytes; other versions are longer. Avoid one hardcoded `read(0x840)` for all future game profiles.

`maker code` at NDS header offset `0x10` is not a complete publisher name. The source banner provides no general 3DS-ready publisher text. For verified Pokémon US ROMs, use an explicit metadata mapping to **Nintendo** as the original publisher, while keeping the homebrew's own independent RSF product code and unique ID.

## Exact conversion requirements

1. Parse `NintendoDsBanner`: `version`, original icon indices, palette, localized title strings, CRC status, optional DSi-specific fields.
2. BGR555 → RGB8 by a documented conversion mapping. Compare 5-bit-preserving and 8-bit-expanded methods; choose one consistently and test against a trusted image decoder. Alpha index zero is transparent as specified by NDS icon semantics; do not turn it into unwanted black/white squares.
3. De-tile 8×8 NDS icon blocks in correct Nintendo tile order, then produce canonical RGBA32 32×32 pixels.
4. Render to **both 48×48 and 24×24** using a consistent nearest-neighbor/pixel-preserving method for pixel artwork, with explicit centering/padding if aspect ratio forces it. Do not bilinearly blur the original icon.
5. Convert each output to RGB565 and 3DS tiled icon order (verify 8×8 swizzle against reference SMDH tools). Preserve transparency by compositing against a deliberately chosen background or applying 3DS SMDH icon-specific transparency semantics; **do not assume source alpha survives RGB565**, which has no alpha channel.
6. Write `SMDH` magic; 16 localized title entries; correct SMDH flags and icon blocks at documented offsets; validate resulting size and image pixel order with an independent reader.
7. Decode source title strings using UTF-16LE with length termination and normalized display/sorting behavior. Keep title bytes intact in exported metadata as far as possible; trim only terminal NULs. Check truncation by UTF-16 code unit count, not Rust byte count.
8. Populate SMDH locales from available DS title languages; explicit fallback for languages DS doesn't contain, normally English from the verified US ROM. Do not incorrectly map DS banner index order into SMDH language slots.
9. Determine short title, long title and publisher independently. Source banner may include line breaks and multiple lines; define a deterministic normalization policy and document it. Expected default long name: "Pokémon HeartGold Version", "Pokémon SoulSilver Version", "Pokémon Platinum Version" only if verified against the actual user's ROM/official retail title; don't hardcode a spelling as fact without local data.
10. Use `gamepack inspect <rom>` to print read-only metadata and normalized mappings without generating outputs.

## Deterministic layout

The published SMDH description gives:
- magic `SMDH` at `0x00`;
- 16 title entries from `0x08`, `0x200` bytes each;
- small icon (24×24) at `0x2040`, 0x480 bytes;
- large icon (48×48) at `0x24C0`, 0x1200 bytes;
- total size `0x36C0` bytes.

Create a buffer of exact length with zeroed reserved fields; set only understood flags; validate via independent reader and direct icon screenshot before shipping. Use explicit little-endian integer helpers.

## Generic/prog-art variant

Generic mode takes the currently maintained Kohjoh/Sinjoh project PNGs and app/publisher labels, not data from any ROM. It is valid to build a generic CIA while `roms=[]` and `--game` is specified. It is **not** valid to invoke original-art mode with no ROM.

## Future DSi animation support

A DSi banner variant may contain up to 8 icon animation bitmaps and palettes plus sequence tokens. Preserve this data in a typed `DsiIconAnimation` representation for possible **animated upper-screen** output; **3DS SMDH itself has only static small and large icons**. None of the presently supported US HG/SS/Pt ROMs requires DSi animated icon handling. That part is roadmap work and should not block shipping current games.

## Tests

- Synthetic 4bpp icon with a distinct pixel in each tile quadrant: source decode ordering correct.
- Every RGB555 edge value; RGB565 packing; NDS indexed transparency handling; 24×24 and 48×48 swizzle roundtrip.
- UTF-16 combining characters, truncation at 0x40/0x80 code-unit limits, line-break normalization, 16 locale slots, fallback policy.
- Bad banner version, invalid CRC, unaligned/out-of-bounds banner pointer, short ROM, maliciously long/no-NUL titles.
- Real ROM icon snapshots compared to a read-only reference decoder, for all versions, in local-only integration tests.
- CIA unpack and examine ExeFS `/icon`; screenshot installed HOME Menu to test display vs local preview, including after reinstall (HOME Menu cache).

## Sources

- https://reverseengineering.wiki/index.php/Fact:Nintendo_DS_ROM_image_(NDS)/struct/Banner
- https://dsibrew.org/wiki/NDS_Format
- https://problemkaputt.de/gbatek.htm (GBATEK NDS cartridge icon/title description)
- https://3dbrew.org/wiki/SMDH
- https://reverseengineering.wiki/index.php/Format:SMDH
