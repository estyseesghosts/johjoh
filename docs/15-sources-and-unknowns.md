# Source trail, verification status and open engineering questions

**Research timestamp:** 2026-11-21. This plan is grounded in checked repository trees and public technical references. It is **not** based on direct inspection of private ROM bytes, local emulator captures, physical-console banners, or a build of new packager code. Avoid presenting proposed model rendering/crop behavior as already verified.

## Repositories checked

### Kohjoh

- Repository tree SHA: `7a98ace91d2da33c63e285ed7240cdf007c4e2d2` on `main`.
- https://github.com/estyseesghosts/kohjoh/blob/main/tools/rompack/verify_rom.py — two current ROM hashes; names and codes.
- https://github.com/estyseesghosts/kohjoh/blob/main/tools/rompack/extract_rom.py — full FAT entries, 129 HGSS ARM9 overlays, manifest naming.
- https://github.com/estyseesghosts/kohjoh/blob/main/tools/rompack/pack.py — header magic, v1 layout, ID-indexed pack.
- https://github.com/estyseesghosts/kohjoh/blob/main/tools/rompack/prepare.py — existing UX and SD paths.
- https://github.com/estyseesghosts/kohjoh/blob/main/tools/forwarder/Makefile — Gold/Silver art, makerom/bannertool, distinct IDs, CIA version at baseline.
- https://github.com/estyseesghosts/kohjoh/blob/main/tools/forwarder/forwarder.rsf — product code, permissions.
- https://github.com/estyseesghosts/kohjoh/blob/main/tools/forwarder/main.c — edition-specific `hb:ldr` chainload target.
- https://github.com/estyseesghosts/kohjoh/blob/main/docs/cia-fwd.md — Luma forwarder architecture.
- https://github.com/estyseesghosts/kohjoh/blob/main/docs/releasing.md — release/version process.

### Sinjoh

- Repository tree SHA: `1774be6ee504f5435ace5160e439501b0bc422b4` on `master`.
- https://github.com/estyseesghosts/sinjoh/blob/master/builder/verify_rom.py — Platinum Rev 0 and Rev 1 SHA-1s.
- https://github.com/estyseesghosts/sinjoh/blob/master/builder/extract_rom.py — NitroFS table traversal.
- https://github.com/estyseesghosts/sinjoh/blob/master/builder/pack.py — same PLATPAK v1 fields, Platinum build ID.
- https://github.com/estyseesghosts/sinjoh/blob/master/builder/prepare.py — output staging.
- https://github.com/estyseesghosts/sinjoh/blob/master/tools/forwarder/build.sh — bundled-tool replacement point.
- https://github.com/estyseesghosts/sinjoh/blob/master/tools/forwarder/build.ps1 — current Windows compile/build path.
- https://github.com/estyseesghosts/sinjoh/blob/master/tools/forwarder/forwarder.rsf — ID/code/permissions.
- https://github.com/estyseesghosts/sinjoh/blob/master/tools/forwarder/main.c — target/loader state.
- https://github.com/estyseesghosts/sinjoh/blob/master/docs/FORWARDER.md — install/runtime.
- https://github.com/estyseesghosts/sinjoh/blob/master/docs/BUILD-INTEGRITY.md — provenance/build guard.

### Silvestris

- Repository tree SHA: `d1db8f0c6cbe80e80fb1dfebbb5c78990d2b9265` on `source-list-shell`.
- https://github.com/estyseesghosts/silvestris/blob/source-list-shell/README.md — GPUI pin and current supported APIs/limitations.
- https://github.com/estyseesghosts/silvestris/blob/source-list-shell/Cargo.toml — Rust 1.98.1, GPUI pin `6b720973027999bae402df23d469026f4cced988`.
- https://github.com/estyseesghosts/silvestris/blob/source-list-shell/crates/silvestris/src/lib.rs — `silvestris::init`, public exports.
- https://github.com/estyseesghosts/silvestris/blob/source-list-shell/crates/silvestris/src/controls/button.rs — `Button`.
- https://github.com/estyseesghosts/silvestris/blob/source-list-shell/crates/silvestris/src/controls/radio.rs — `RadioGroup`.
- https://github.com/estyseesghosts/silvestris/blob/source-list-shell/crates/silvestris/src/controls/progress.rs — `ProgressIndicator`.
- https://github.com/estyseesghosts/silvestris/blob/source-list-shell/docs/shell.md — measured shell API; v1 app need not use full shell layout.
- https://github.com/estyseesghosts/silvestris/blob/source-list-shell/docs/exceptions.md — native/platform gaps to consult.

## Primary format/technical sources

- https://dsibrew.org/wiki/NDS_Format — DS/DSi ROM header and banner pointer.
- https://problemkaputt.de/gbatek.htm — DS icon/title banner and animated DSi icon formats.
- https://reverseengineering.wiki/index.php/Format:Nintendo_DS_ROM_image_(NDS) — ROM header/FNT/FAT/overlay layout.
- https://reverseengineering.wiki/index.php/Fact:Nintendo_DS_ROM_image_(NDS)/struct/Banner — banner versions/lengths/icon layout.
- https://3dbrew.org/wiki/SMDH — 3DS localized app titles and 24/48 RGB565 icons.
- https://reverseengineering.wiki/index.php/Format:SMDH — SMDH offsets and tiled format.
- https://3dbrew.org/wiki/CBMD — 3DS banner container/CGFX/CWAV.
- https://3dbrew.org/wiki/Makerom — NCCH/CIA structure.
- https://github.com/3DSGuy/Project_CTR/tree/master/makerom — makerom implementation, MIT license.
- https://github.com/diasurgical/bannertool — bannertool, MIT license.
- https://ds-pokemon-hacking.github.io/docs/generation-iv/resources/hgss-file_structure/ — mapping from HGSS `/a/0/4/6` to title sequence and Platinum named path.
- https://ds-pokemon-hacking.github.io/docs/generation-iv/resources/sprite_locations/hgss-sprite_locations/#title-screen-graphics — source member index for HG/SS logos/halos/Ho-Oh/Lugia, palette blend observation.
- https://ds-pokemon-hacking.github.io/docs/generation-iv/resources/sprite_locations/pt-sprite_locations/#title-screen-graphics — Pt title NARC.
- https://github.com/pret/pokeplatinum/blob/main/docs/3d_rendering.md — Giratina NARC member 1 model / member 2 model animation / member 0 texture animation API example.
- https://projectpokemon.org/rawdb/platinum/ — Platinum file index.

## Confirmed facts vs assumptions

**Directly observed in current repositories:** three forwarder variants, title IDs/target paths and pack format, binary assembly tools and private data extraction routines, Silvestris crate/API set and GPUI source pin, four ROM SHA-1 versions.

**Documented externally but not locally byte-validated:** HGSS title NARC member mapping 6_0/1/2/3/4/15/17/20/25/34/35/36/37; Platinum title NARC and Giratina members 0/1/2; NDS and SMDH format layouts.

**Implementation hypotheses requiring experiments:** precise HG/SS/Pt selected title frame and corresponding animation pose, exact camera/projection and lighting, 2D-vs-3D composition and blending, final banner crop, whether a minimal headless CPU rasterizer can achieve reference quality efficiently, whether bundled tools behave reproducibly across all targets.

**Legal/redistribution work:** target-specific bundled binaries should be compiled from pinned, audited tool sources; verify transitive third-party license terms, platform linking and the Silvestris/font assets' notices. User-generated Nintendo artwork must not be distributed.

## Unknowns to close before design freeze

1. Exact title state source functions/overlay/animation timing in the currently pinned `pret/pokeheartgold` and `pret/pokeplatinum` repos and Kohjoh/Sinjoh ports.
2. Full member magic/type inventory of each title NARC for each current ROM, including compression and external dependencies.
3. Which original frame best balances literal visual fidelity with 256×128 banner readability for each legendary and logo.
4. Whether any title resources are generated at runtime in ways requiring command emulation vs direct layered composition.
5. Detailed `makerom`/`bannertool` build reproducibility and runtime dynamic dependencies per target OS.
6. Native GPUI+Silvestris support/test readiness on Linux/macOS at the selected GPUI commit; don't substitute egui.
7. Exact locale string content and publisher normalization when the user's valid NDS banner title differs from the preferred official 3DS text formatting.
8. 3DS HOME Menu icon/banner cache invalidation and version-install behavior tested on physical Old 3DS.
9. Safety of output directory replacement across FAT32/exFAT, including power-loss cleanup strategy.
10. Legal availability of distributable **precompiled game 3DSX and forwarder ELFs**, distinct from copyrighted original game assets; verify release component policies.

## If a link or identifier changes

Prefer inspecting the exact pinned repository commit and following renamed files over trusting this plan blindly. Refresh the baseline manifest and document changes before coding. Any corrected technical fact should be reflected in the profile/compiler/tests, not only the prose.
