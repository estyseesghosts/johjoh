> **Historical design note.** `docs/20-appliance-ui.md` is normative for this pass. Programmer art, packaging modes, bundled runtime `.3dsx` files and theme/mode choices described below no longer exist; see `docs/09` and `docs/17` for the current CLI and release contract.

# Dependency-ordered implementation backlog (ready to file as issues)

Each issue includes touched areas, tasks, tests and an exit criterion. Owners/priorities are suggestions; no issues have been filed by this document.

## Milestone M0 — baseline capture / compatibility contract (P0)

### GP-001 — Pin game/forwarder/Silvestris references
**Files:** `bundled/manifests/`, `crates/gamepack-profiles/`, `docs/repo-baseline.md`.
**Tasks:** record Kohjoh/Sinjoh/Silvestris revisions, verified ROM SHA-1s, 3DSX/ELF/RSF hashes, title IDs, launch paths, current builders, Rust/GPUI pin. Build `GameProfile` schema and validation. **Acceptance:** profile manifest validated, no floating binary download or unknown hashes; conflict causes early fail.

### GP-002 — Baseline current PAK outputs
**Files:** `tools/parity/`, `tests/fixtures/` (synthetic only).
**Tasks:** run existing Python `prepare` on each locally held verified ROM and record non-copyrighted metadata (sizes/counts/build IDs/hashes); record differing HGSS/Platinum manifest/overlay behavior. **Acceptance:** four local baseline reports reproducible; no `.pak`/ROM in Git.

### GP-003 — Baseline forwarders, makerom, bannertool
**Files:** `bundled/native/`, `bundled/game/`, `docs/forwarder-oracle.md`.
**Tasks:** compile/archive edition-specific forwarder ELF+RSF, verify current CIA identity and launch semantics; pin build-tool source commits, native builds and test command. **Acceptance:** three generic CIAs independently parse and launch; no devkitPro at runtime.

## Milestone M1 — Rust ROM and PAK parity (P0)

### GP-010 — Safe NDS header + ROM verification
**Files:** `crates/gamepack-rom/src/header.rs`, `verify.rs`, `profiles.rs`.
**Tasks:** parse byte fields with endian checks, ROM sizes, version hash allowlist, banner pointer, informative errors; streaming SHA-1. **Acceptance:** 4 positives and malformed/other-region rejects; input never modified.

### GP-011 — FNT/FAT/overlay and NitroFS reader
**Files:** `crates/gamepack-rom/src/{nitrofs,overlay,narc}.rs`.
**Tasks:** strict FNT traversal, anonymous IDs, overlay map, bounded NARC member reader. **Acceptance:** file ID/path/size/offset parity against existing builders for all 4 ROMs, fuzz corpus for invalid structures.

### GP-012 — Streaming PLATPAK writer and read-back verifier
**Files:** `crates/gamepack-pak/src/{write,read,layout}.rs`.
**Tasks:** same `<8sI32s20sI>` header, `<III>` index, 4-byte padding, game-specific build ID, byte source streaming. **Acceptance:** exact `.pak` SHA-256 match against current Python oracles for all 4 supported ROMs; bounded memory.

## Milestone M2 — icon and localized identity (P0)

### GP-020 — NDS banner/DSi-ready decoder
**Files:** `crates/gamepack-art/src/nds_banner.rs`.
**Tasks:** offset 0x68, version/CRC, tiled 4bpp icon, BGR555 palette, UTF-16 title strings, optional future DSi representation. **Acceptance:** icon pixel/locale tests and local verified-ROM parity; bad CRC rejected.

### GP-021 — Native SMDH writer + independent inspector
**Files:** `crates/gamepack-ctr/src/smdh.rs`.
**Tasks:** RGB565 24/48 icons, tiling, 16 locale records, game title/publisher, flags, short/long policy, full readback. **Acceptance:** 0x36C0 SMDH validates independently, source icon visually faithful in emulator/hardware, no user asset bundled.

## Milestone M3 — **mandatory full title scenes** (P0, release blocker)

> **Status (2026-11-21):** implemented in `crates/johjoh-art` (issue #1). See `docs/18-title-scene-evidence.md` for the renderer, the per-game SceneEvidence and what remains unverified.
Still open: reference-capture comparison (GP-035 metrics), Platinum Rev 0 parity and HOME Menu checks.

### GP-030 — NARC/Nitro 2D graphics decoders
**Files:** `crates/gamepack-art/src/{narc,ncgr,nclr,nscr,ncer,nanr,compression}.rs`.
**Tasks:** inspect actual title NARC members, implement required tile map/palette/cell animation plus compression/wrappers as needed; synthetic fixtures. **Acceptance:** true title logo + halos at correct native positions for both HG/SS and Platinum; source member audits recorded.

### GP-031 — NSBMD, textures and animation for stills
**Files:** `crates/gamepack-art/src/{nsbmd,nsbtx,nsbca,nsbta,nsbtp,render3d}.rs` (include only actually used formats).
**Tasks:** inspect Ho-Oh/Lugia/Giratina resources, decode model/joints/materials/vertices/textures/animation at scene frame; deterministic title-only rasterizer. **Acceptance:** all three model silhouettes/materials/poses match local reference within documented criteria; runs headless on OS matrix.

### GP-032 — HG title scene
**Files:** `crates/gamepack-art/src/recipes/heartgold.rs`, `resources/recipes/heartgold.toml`.
**Tasks:** source-trace title frame/timing; NARC `6_3`, `6_4`, `6_34`, `6_35`, `6_25`, logo map/footer, palette blend; composite 2D + 3D. **Acceptance:** correct frame 256x192, correct static 256x128 with Ho-Oh, local reference comparison signed off.

### GP-033 — SS title scene
**Files:** `crates/gamepack-art/src/recipes/soulsilver.rs`, `resources/recipes/soulsilver.toml`.
**Tasks:** logo `6_1`/`6_2`, halo `6_36`/`6_37`, Lugia `6_20`, camera, layer priority, crop. **Acceptance:** correct frame/crop and local reference with actual ROM-derived Lugia; no HG substitution.

### GP-034 — Platinum title scene, both revisions
**Files:** `crates/gamepack-art/src/recipes/platinum.rs`, `resources/recipes/platinum.toml`.
**Tasks:** title NARC source inventory; Giratina member 1 + animations members 2/0, original logo/bg and scene state; Rev0/Rev1 parity. **Acceptance:** actual Giratina from ROM and title screen 256×192/256×128 matching selected reference for both revisions.

### GP-035 — Diagnostic scene preview and quantitative review
**Files:** `crates/gamepack-art/src/audit.rs`, `gamepack-cli render-title`, `tools/reference/`.
**Tasks:** local layer dumps, selected frame metadata, pixel/palette diff against developer-local captures, crop overlay, no copyrighted test images in Git. **Acceptance:** each of GP-032..034 has a replayable recipe/version and documented image metrics.

## Milestone M4 — CIA compiler and output stage (P0)

### GP-040 — Cross-platform bundling and child process runner
**Files:** `crates/gamepack-ctr/src/tools.rs`, `bundled/native/*`, `bundled/licenses/`.
**Tasks:** pinned MIT tools, Windows/Linux/macOS prebuilds, SHA-256 check, process execution without shell, timeout/cancel/reap/stderr handling. **Acceptance:** full generic forwarder build on clean machines with no installed tools and no network.

### GP-041 — Generic and personalized CIA assembly
**Files:** `crates/gamepack-ctr/src/{banner,cia,inspect}.rs`.
**Tasks:** support 3 game-specific ELFs/RSFs, new local SMDH and title banner or generic art, packaged CIA version, independent inspection. **Acceptance:** correct identity and banner/icon for all 3 games; no ROM in generic mode.

### GP-042 — Transactional SD-card staging
**Files:** `crates/gamepack-core/src/{plan,stage,commit,verify}.rs`.
**Tasks:** full SD layout, preserve `.sav`, collision checking, atomic temp writes/journal, batch, cancel, file verification. **Acceptance:** power interruption/cancel simulation leaves no overwritten save or falsely completed package.

## Milestone M5 — accessible interfaces (P1, before v1 release)

### GP-050 — CLI commands and JSON events
**Files:** `crates/gamepack-cli/`.
**Tasks:** `inspect`, `plan`, `build`, `forwarder`, `verify`, `render-title`; stable output kinds, structured errors/progress. **Acceptance:** all core paths available headlessly and exit codes tested.

### GP-051 — GPUI + Silvestris one-window GUI
**Files:** `crates/gamepack-gui/`.
**Tasks:** pinned Silvestris, init/fonts/theme, native browse/drop, original/programmer mode, full/CIA/data, progress, cancel, local title preview, diagnostics. **Acceptance:** no egui, no UI blocking, four themes and keyboard-only path tested.

### GP-052 — OS-native distribution and clean machine QA
**Files:** `.github/workflows/release.yml`, `packaging/`, `docs/install.md`.
**Tasks:** Windows native archive/installer, Linux package, macOS app, bundled makerom/bannertool and game ELF/3DSX manifests, offline smoke tests. **Acceptance:** end user opens GUI or CLI without toolchain installations on all claimed platforms.

## Milestone M6 — device validation and launch (P0 release gate)

### GP-060 — End-to-end hardware tests / release gate
**Files:** `tests/e2e/`, `docs/hardware-test-log.md`.
**Tasks:** install both generic and original icon/banner versions sequentially for all games on Old 3DS, test icon caches, forwarder missing-game error path, title ID, correct 3DSX/PAK loader, launch+exit, no save loss. **Acceptance:** all 3 game variants and both art modes pass, signed off with locally held evidence; no test ROM/images in public repo.

## After v1 (P2, not release blockers)

- GP-070: native 3DS CGFX animated banner authoring investigation.
- GP-071: Ho-Oh/Lugia/Giratina model+animation export into interactive upper-screen banner.
- GP-072: DSi animated icon timeline parsing for future compatible titles and upper-screen interpolation.
- GP-073: enhanced preview, localization/edition support beyond existing verified US ROMs.
- Explicitly **not planned now**: native self-contained game CIA embedding `.pak`, RomFS/save archive migration, retail title ID impersonation, build-time devkitPro installation.

## Dependency graph

```text
GP-001 -> GP-002 -> GP-010/011 -> GP-012
  |                         +----> GP-020 -> GP-021
  |                         +----> GP-030 -> GP-031 -> GP-032/033/034 -> GP-035
  +-> GP-003 -> GP-040 --------------------+-------> GP-041
                                GP-012 + GP-041 -> GP-042
                                GP-042 -> GP-050/051/052 -> GP-060
```

**Critical path** is M3 title model/static composition correctness, not GUI design. It should be started in parallel with format parity using independent agents with shared resource/scene API contracts. Do not mark M3 complete based on only logo/backdrop composition.
