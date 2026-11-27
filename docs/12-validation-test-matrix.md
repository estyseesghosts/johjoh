> **Historical design note.** `docs/20-appliance-ui.md` is normative for this pass. Programmer art, packaging modes, bundled runtime `.3dsx` files and theme/mode choices described below no longer exist; see `docs/09` and `docs/17` for the current CLI and release contract.

# Verification and acceptance test matrix

A successful `makerom` exit, a visually plausible banner, or an emulator launch is **not sufficient**. Requirements cover source-data identity, pack format, title reconstruction, CIA structure, SD layout and physical-console behavior.

## Testing levels

**Level 0: public synthetic tests.** No proprietary Nintendo data. Synthetic NDS headers/banner/icon, synthetic FAT/FNT/NARC, synthetic DS graphics/model inputs, synthetic simple BG/3D frame and legal project-owned generic art. Run on every PR.

**Level 1: local ROM parity.** Developer supplies one of the currently verified clean US ROMs; files remain local; compare output to current Python builders and the local reference title scene. Never commit screenshots, extracted images, test PAKs or generated original-art CIAs.

**Level 2: CIA and HOME Menu integration.** Independently inspect makerom-produced CIA; use generic art on public CI, original art only on trusted local machines. Verify 3DSX forwarder to game runtime and Luma loader-restoration contract in emulator and on physical hardware.

**Level 3: release QA.** Test platform installers/portable archives on clean Windows, Linux and macOS systems lacking Rust, devkitPro, Python, makerom/bannertool on PATH, and internet connectivity.

## Functional tests by feature

| Area | Positive acceptance | Negative/edge checks |
|---|---|---|
| ROM identity | All 4 allowed hashes -> correct game/revision | Wrong region, trimmed, patched, corrupt, short, modified header |
| FNT/FAT | Correct IDs, paths and file extents | Overflow, overlap hazards, cyclic FNT, unsafe name, huge count |
| HGSS overlays | 129 unnamed ARM9 overlays preserved | Wrong overlay size/ID, duplicate IDs, unnamed fallback collision |
| PAK | Full file SHA-256 equality to Python oracle | Wrong build ID, payload changed after hash, disk full |
| DS title banner | CRC/version, proper locale and icon pixels | Wrong pointer, invalid CRC, malformed UTF-16, unknown version |
| SMDH | 16 localized slots + 24/48 pixel-accurate icons | Tile swizzle, RGB565, title truncation, incomplete publisher |
| Title compositor | Full HG/SS/Pt scenes with legendaries from ROM | Missing 3D textures, wrong frame/pose, missing layers, crop distortion |
| Makerom/bannertool | Valid generated CIA; offline bundled binaries | Missing tool, invalid resource hash, subprocess failure |
| Forwarding | Correct game launches from original/homebrew CIA | Missing 3DSX, restoration after error, gold/silver cross-launch |
| Generic without ROM | 3 edition CIAs from project-owned art | `--art original` without ROM must refuse |
| Complete SD staging | Full correct folders and matched binaries | Existing `.sav`, conflicting generated file, FAT filesystem, low space |
| GUI | Native responsive UI, controlled progress, 4 themes | Resize, theme switch, cancel, file dialog/drag-drop, DPI |
| CLI | Structured JSON, exit codes, batch, no-display usage | Bad args, Unicode paths, multiple game output collisions |
| Release | Runs completely offline without DKP/Python | Empty host toolchain, missing shared libs, malformed zip |

## Title reference capture protocol

1. Use legally obtained, clean local ROM matching supported hash. Record emulator version/config, BIOS source (without distributing BIOS), top-screen output, title entry event, title-state elapsed frame and selected frame.
2. Capture **256×192 native top frame** and, when possible, independent BG/3D layers / renderer state using local patched emulator or port diagnostics. Do not substitute browser-sourced screenshots, which often differ in pose, cropping and filtering.
3. Confirm resource inventory and title frame with the original decomp's load/update/draw sequence. Reference screenshot only supplies expected pixels; source is needed for exact time-dependent logic.
4. Generate packager 256×192 image, compute pixel difference heatmap, per-layer alpha/palette analysis, logo/legendary bounding boxes. Establish thresholds and tolerance rationale in a local `reference-manifest.json` stripped of image bytes for public commit.
5. Compare 256×128 cropped banner at intended virtual HOME Menu size; avoid subjective 'looks okay' as a substitute for source parity.
6. Install locally generated CIA on a physical Old 3DS. Verify menu icon label/publisher, top banner placement/contrast, title launch, return to HOME Menu, and no banner problems after reinstall/clear cache procedure.
7. Re-run on both Platinum revisions. Even if the data/NARC content matches, tests must prove the accepted map, not assume it.

## Reference metrics and acceptance thresholds

Numeric thresholds must come from a **baseline study**, not an invented fixed value. Suggested process:

- Flat 2D layers: exact palette-quantized pixels wherever the original formats have been implemented; exact BG tile positions and opacity where the source is deterministic.
- 3D region: track pixel mismatch/SSIM, silhouette overlap, joint/camera alignment, lighting deviation; establish per-title threshold by differential image and review of platform render variances.
- final banner: 256×128 exact dimensions, chosen subject fully or appropriately framed, text/logo legibility verified at actual HOME Menu size; no warping, stretch, wrong copyright/publisher title.
- All 3 games require signoff; one passing game's scene compositor does not certify the others.

## Format-level golden artifact tests

- `SMDH`: assert magic, exact byte length `0x36C0`, title records, language policy, publisher and RGB565 8x8 swizzle from independent parser; render icon back to PNG as comparison.
- `BNR`: assert appropriate header/CBMD/CGFX and CWAV structure from independent parser or `ctrtool`; format specifics and length vary with bannertool version, therefore store versioned expectations.
- `CIA`: title/product identity, version, ExeFS icon and banner, executable/RSF permissions, no game data leaked, expected number of contents; compatibility smoke test with both generic/original art.
- `PAK`: header, count, entries, payload offsets and per-file source SHA-256, file roundtrip, match current Python oracle output size/hash.
- `Build manifest`: source hash (optional masked in human logs), game/version, artwork origin, scene frame/recipe version, ELF/3DSX hashes and output hashes.

## Performance/resource budgets (measure then fix)

- Streaming PAK should maintain bounded RAM independent of 128 MiB source; target <256 MiB process RSS for format-only operations on all OSes, adjust based on measured GUI + renderer overhead.
- Do not load all ROM assets into memory; scene renderer caches only required NARC assets.
- UI must remain interactive throughout title rendering and makerom. Reports include peak RSS, processing bytes/s and per-stage timings; no unsupported runtime estimates in user UI.
- The title renderer may be computationally expensive at build time, but final image quality/correctness outranks build speed. Optimize using profiles after correctness.

## Test infrastructure

- Unit tests for `gamepack-rom` `gamepack-pak` `gamepack-art` `gamepack-ctr`; mutation and fuzz tests for readers and decompression.
- Contract tests for `GameProfile` JSON/TOML schema and profiles' related bundled binaries.
- Integration tests driving `gamepack build` in temp dirs with ephemeral files; start failing makerom/bannertool shim executables to test error/reap/cleanup.
- Golden tests for **synthetic** 2D+3D compositing and crop; local-only copyrighted reference goldens.
- Physical hardware test log template: console model/firmware/Luma version, CIA title ID, art mode, ROM hash/revision, app port version, install scenario, menu screenshot kept private, launch result and return behavior.

## Exit criteria

No v1 release while any profile lacks a correct automatic title compositor; while Windows/Linux/macOS GUI+CLI packaging relies on a user-installed external tool; or while generated forwarders fail launch on O3DS. Generic-only development snapshots are allowed, labelled incomplete.
