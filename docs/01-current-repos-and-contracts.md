> **Historical design note.** `docs/20-appliance-ui.md` is normative for this pass. Programmer art, packaging modes, bundled runtime `.3dsx` files and theme/mode choices described below no longer exist; see `docs/09` and `docs/17` for the current CLI and release contract.

# Current repositories and immovable runtime contracts

## Verified repository snapshot (2026-11-21)

| Repo | Branch | Tree SHA | Key observations |
|---|---|---|---|
| `estyseesghosts/kohjoh` | `main` | `7a98ace91d2da33c63e285ed7240cdf007c4e2d2` | 2 variants, Python PAK builder, Makefile CIA forwarder, Luma launcher |
| `estyseesghosts/sinjoh` | `master` | `1774be6ee504f5435ace5160e439501b0bc422b4` | Platinum Python PAK builder, PowerShell/Bash CIA forwarder, Luma launcher |
| `estyseesghosts/silvestris` | `source-list-shell` | `d1db8f0c6cbe80e80fb1dfebbb5c78990d2b9265` | Standalone GPUI library, Aqua/Geist themes, incomplete native-platform parity |

**Recheck these refs before implementation.** Branches advance. Use the SHAs only as baseline references, not permanent floating version selectors.

### Kohjoh files to trace

- `tools/rompack/{verify_rom.py,extract_rom.py,pack.py,prepare.py}`: supported SHA-1s; validation; NitroFS parsing; ID-indexed pack; SD staging.
- `tools/forwarder/{Makefile,forwarder.rsf,main.c,gold-icon.png,gold-banner.png,silver-icon.png,silver-banner.png,silence.wav}`: current CIA target, titles, product codes, makerom inputs.
- `tools/game/hgss_game.py`: game variant build logic and SMDH/3DSX names.
- `src/app/main.c`: restoration of forwarder loader state and actual app startup.
- `docs/cia-fwd.md`, `docs/releasing.md`: lifecycle and versioning.

### Sinjoh files to trace

- `builder/{verify_rom.py,extract_rom.py,pack.py,prepare.py}`.
- `tools/forwarder/{build.sh,build.ps1,forwarder.rsf,main.c,make_assets.py,icon.png,banner.png,silence.wav}`.
- `engine/app/main.c`: Luma loader-restore handling; `docs/FORWARDER.md`.
- `tools/build.*`, `docs/BUILD-INTEGRITY.md`: release executable provenance and locking.

### Shared PAK v1 on disk

- Magic `PLATPAK\0` (8 bytes); version `1` (little-endian u32).
- Header `<8sI32s20sI>` = 68 bytes: magic, version, 32-byte NUL-padded build ID, 20-byte binary ROM SHA-1, file count.
- Entry `<III>` = file ID, absolute pack offset, file length; 12 bytes each.
- Header + index followed by 4-byte alignment then payloads in file ID order with 4-byte padding.
- Expected build IDs: `heartgold-nitrofs-1`, `soulsilver-nitrofs-1`, `platinum-nitrofs-1`.
- Game loading relies on FAT numeric IDs; paths are for extracting/manifests, not pack lookups. No opportunistic ID compaction or dropped nameless records.
- Reproduce existing byte order and padding. In particular, do not let an iterator sorted by path replace an iterator sorted by file ID.

### Forwarder runtime

- Kohjoh's `main.c` uses `EDITION` to choose `/3ds/kohjoh-gold.3dsx` or `/3ds/kohjoh-silver.3dsx`; Sinjoh points at `/3ds/sinjoh-platinum.3dsx`.
- Both first check that the target exists, then use Luma `hb:ldr` SetTarget/SetArgv, save the previous selected title, assign their own title and chain back, and rely on the launched 3DSX to restore loader selection.
- `.cia` is a **shortcut**, not an alternative game executable; packing game data into this CIA would not make the port read those data and would violate v1 scope.
- Current RSF configurations include `CanWriteSharedPage: true` and `PermitMainFunctionArgument: true`; copy verified project-specific RSFs when producing bundled ELF/build metadata. Do **not** synthesize a trimmed RSF without verifying capabilities.
- Changing only ExeFS icon/banner should not change title identity or SD paths. Do not reuse retail Nintendo title IDs or product codes.

### Current canonical identities

| Profile | UniqueId | Product code | 3DSX SD path | PAK SD path |
|---|---|---|---|---|
| HG | `0xD7101` | `CTR-H-KJGH` | `/3ds/kohjoh-gold.3dsx` | `/3ds/kohjoh/data/heartgold.pak` |
| SS | `0xD7102` | `CTR-H-KJSH` | `/3ds/kohjoh-silver.3dsx` | `/3ds/kohjoh/data/soulsilver.pak` |
| Pt | `0xD7103` | `CTR-H-SNJH` | `/3ds/sinjoh-platinum.3dsx` | `/3ds/sinjoh/data/platinum.pak` |

Note: the final 3DS application title ID is derived from RSF category/UniqueId; do not treat the 20-bit UniqueId alone as a complete 64-bit title ID. Use reference makerom output as oracle.

### Programmer-art mode

- Generic Kohjoh assets: `gold-icon.png`, `gold-banner.png`, `silver-icon.png`, `silver-banner.png`.
- Generic Sinjoh assets: `icon.png`, `banner.png` (with `make_assets.py` used at developer time).
- Generic mode **does not** require the ROM or PAK and may produce a CIA only. A complete SD bundle still requires a verified ROM to supply game data.
- A user selecting generic *artwork* while packaging their ROM still gets the normal `.pak` and `.3dsx`, just generic CIA metadata.

### Release pairing

Adopt a signed/hardcoded release-component manifest. Each game profile must point to:

- Exact forwarder ELF SHA-256, RSF bytes/hash, expected unique ID/product code/launch path.
- Matching normal `.3dsx` SHA-256 and port version/build ID; don't stage profile/debug builds by accident.
- PAK format version/build ID and accepted ROM digests.
- Generic art hash and the applicable toolchain/packager versions.

Never infer compatibility from filename similarity or version ordering. Fail early if release artifacts are missing, mismatched, or silently updated. The packager cannot make a stale port understand a new PAK format.

### Upstream integration requirement

Kohjoh and Sinjoh CI should produce **versioned manifest + forwarder ELF + 3DSX** for inclusion in the packager's own release build. The packager must not depend on a user's local source checkout. A change to forwarder title ID, target string, ELF, game pack build ID, or app ABI must be deliberately coordinated.
