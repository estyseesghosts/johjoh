> **Historical design note.** `docs/20-appliance-ui.md` is normative for this pass. Programmer art, packaging modes, bundled runtime `.3dsx` files and theme/mode choices described below no longer exist; see `docs/09` and `docs/17` for the current CLI and release contract.

# CIA forwarder packaging, bundled makerom/bannertool, validation

## Strict scope

**Only forwarders.** The output CIA contains a small Luma homebrew loader executable and its 3DS HOME Menu SMDH/banner. It **does not** contain `.pak`, source `.nds`, the game runtime, or its assets beyond the user-derived SMDH and static title banner. A standalone CIA does not run without the correct SD-card `.3dsx` and its separately installed `.pak`.

## Build inputs resolved from a pinned release profile

| Game | Forwarder ELF | RSF | Identity | Target path |
|---|---|---|---|---|
| HG | Kohjoh Gold precompiled ELF | Gold-transformed Kohjoh RSF | `0xD7101`, `CTR-H-KJGH` | `/3ds/kohjoh-gold.3dsx` |
| SS | Kohjoh Silver precompiled ELF | Silver-transformed Kohjoh RSF | `0xD7102`, `CTR-H-KJSH` | `/3ds/kohjoh-silver.3dsx` |
| Pt | Sinjoh precompiled ELF | Sinjoh RSF | `0xD7103`, `CTR-H-SNJH` | `/3ds/sinjoh-platinum.3dsx` |

The forwarder compiled code is edition-dependent in Kohjoh (its `EDITION` macro changes the target). **Do not use one Kohjoh ELF for both games.** Profile CI must verify ELF/RSF pairing before bundling. Keep forwarder privilege settings from verified project RSFs. Validate actual makerom-generated 64-bit title IDs with reference output rather than inferring from UniqueId only.

## Dependency strategy

- Build `makerom` from https://github.com/3DSGuy/Project_CTR (MIT license) and `bannertool` from https://github.com/diasurgical/bannertool (MIT license), pinned to audited commits and compiled in reproducible CI jobs.
- Bundle **prebuilt target-native binaries** for Windows x86_64, Linux x86_64, macOS arm64 and macOS x86_64 (if feasible; if any platform cannot be supported at v1, block supported-platform claim and document exactly why). Consider Linux dynamic library linkage and distribution through AppImage or compatible supported baselines.
- Inspect transitive dependencies and per-binary licensing. Include license/attribution files and exact source commit links in the release.
- Do **not** use the host `PATH` for normal execution; select only the verified bundled binary. Provide `--tool-override` only for an advanced developer mode with conspicuous override provenance.
- Before execution, SHA-256 verify executable and forwarder ELF/RSF. Store target platform + version + known hash in the embedded bundle manifest.
- Windows child processes: quote as structured argument vector, no `cmd.exe /c` or PowerShell string interpolation. Linux/macOS: same, no `/bin/sh -c`. Use restrictive permissions and a private writable temp dir. Avoid running executables supplied in the ROM or extracted NARC.

## Banner/SMDH build procedure

Original mode:

1. `read_verified_rom` → `NdsBanner` → canonical icon + localized metadata.
2. `compose_title_scene` → `banner-image.png` in private staging (256×128 exact; no corrupt alpha; title/legendary visible).
3. `write_smdh` with all 16 localized title records, publisher and correct RGB565 24/48 icons. Independently inspect SMDH before packaging.
4. `bannertool makebanner -i <staged-banner-image.png> -a <bundled-silence.wav> -o <staged-banner.bnr>`.
5. `makerom -f cia -o <tmp.cia> -target t -exefslogo -rsf <profile.rsf> -elf <verified-forwarder.elf> -banner <staged-banner.bnr> -icon <staged-icon.smdh> -major M -minor N -micro P`.
6. Inspect result and commit only if all checks pass.

Generic mode:

1. No ROM required for CIA-only. Use bundled project-owned PNG icon and banner, project short/long labels and publisher, and the same verified ELF/RSF.
2. Same `bannertool` + `makerom` packaging path; generic and original titles have identical title IDs and 3DSX target paths.
3. An optional full SD bundle in generic-art mode still requires a verified ROM for `.pak` generation.

Above commands reflect existing Kohjoh/Sinjoh recipes. **Confirm exact `makerom` version/argument handling and version fields on reference builds.** Do not rely on source code changing concurrently between bundling and compilation.

## Key metadata distinctions

- Original game title/publisher in SMDH may imitate retail textual metadata, but **RSF title identity and application title ID must remain homebrew-specific**.
- `Title` in RSF is not the same as localized SMDH strings; don't replace product code with the retail NDS game code.
- Existing CIA version numbers are currently set manually by the ports (`Kohjoh` micro 5, `Sinjoh` micro 2 at baseline). Derive version from the **packaged forwarder release**, not the packager's own version; don't write `0.0.0` and accidentally downgrade/overwrite wrong build.
- Generic and personalized CIA with the same title ID cannot be installed simultaneously as separate apps. Installation replaces/upgrades the title. Warn users, especially about HOME Menu caching of icon/banner after reinstall.

## Independent verification after makerom

- Use `ctrtool` in developer CI as an **independent verifier** (not required for end user), or implement a minimal read-only CIA/TMD/NCCH/ExeFS inspector in Rust.
- Check CIA content count, title ID, product code, version, `/icon` exact SMDH SHA-256, `/banner` valid signature/structure/expected size, executable hash or stable metadata, and no additional Nintendo game data/ROMFS.
- Attempt unpack/readback and validate displayed title/icon/banner via an independent parser. `makerom` success code alone is insufficient.
- Test install/launch on Old 3DS using Luma + FBI, missing-3DSX error path, correct loader restoration, HG/SS version isolation, Sinjoh selection, and a restart after failure.
- Validate 3DSX file and `.pak` are correctly staged even if `--out=full` selected generic artwork.

## Asset safety

- No user ROM bytes or generated title artwork in caches outside explicit temp/output; remove temp after success/failure.
- Do not distribute `.smdh`, `.bnr` or `.cia` built with original icons/banner images.
- Project-owned programmer art may be redistributed if its assets and fonts are licensed for that use; preserve notices.
- CI must assert every bundled generic visual and 3DSX/ELF input is classified as redistributable, and no private `*.nds`, extracted `title-layers`, `*.pak` or personalized CIA enters artifacts.

## Versioned manifest example

```toml
manifest_version = 1
packager_release = "0.1.0"

[tools.windows-x86_64.makerom]
file = "bin/win-x64/makerom.exe"
sha256 = "REPLACE_WITH_VERIFIED_SHA256"
license = "MIT"

[games.heartgold]
rom_sha1 = ["4fcded0e2713dc03929845de631d0932ea2b5a37"]
pak_build_id = "heartgold-nitrofs-1"
unique_id = "0xD7101"
product_code = "CTR-H-KJGH"
target_3dsx = "/3ds/kohjoh-gold.3dsx"
forwarder_elf = "bundled/game/kohjoh-gold-forwarder.elf"
forwarder_elf_sha256 = "REPLACE_WITH_VERIFIED_SHA256"
app_3dsx_sha256 = "REPLACE_WITH_VERIFIED_SHA256"
```

`REPLACE_WITH_VERIFIED_SHA256` is intentional: **do not manufacture binary hashes before compiling and checking release inputs**. Add fields for repo commit, port version, RSF hash, CIA version, tool versions, developer signature and supported platforms.
