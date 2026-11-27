> **Historical design note.** `docs/20-appliance-ui.md` is normative for this pass. Programmer art, packaging modes, bundled runtime `.3dsx` files and theme/mode choices described below no longer exist; see `docs/09` and `docs/17` for the current CLI and release contract.

# Build/release pipeline, security, privacy, licensing

## Release components and targets

| Target | GUI | CLI | prebuilt tools | status/gate |
|---|---|---|---|---|
| Windows 11 x86_64 | GPUI + Silvestris | native `.exe` | `makerom.exe`, `bannertool.exe` | mandatory; initial primary hardware |
| Linux x86_64 | GPUI + Silvestris | ELF | native makerom/bannertool | mandatory; X11/Wayland smoke tests |
| macOS arm64 | GPUI + Silvestris | Mach-O | arm64 binaries | mandatory; native smoke tests |
| macOS x86_64 | GPUI + Silvestris | Mach-O | x64 binaries | targeted; decide universal binary or dedicated archive and document availability |

**End-user releases bundle compiled executables; source builders can require Rust and dev tooling but end users cannot.** Use CI platform-native builds with locked Cargo deps. GPUI/Silvestris baseline currently pins Rust 1.98.1 and a specific GPUI source commit; do not quietly upgrade to unrelated GPUI versions. Confirm Silvestris compiles and runs on each platform before promising a release there.

Package installed app or portable distribution with resource layout:

```text
resources/
  manifest.toml
  licenses/
  tools/<os>-<arch>/{makerom,bannertool}
  games/<game>/{forwarder.elf,forwarder.rsf,game.3dsx}
  generic-art/<game>/{icon.png,banner.png}
  banner/silence.wav
```

All components carry SHA-256 and source provenance. Mac app resources reside inside `.app/Contents/Resources/`, Windows adjacent/in program assets, Linux within AppImage/app resource directory. Use a robust `AssetLocator` abstraction; never rely on current working directory.

## Build provenance

1. Kohjoh/Sinjoh CI publishes **prebuilt, compiler-produced, matched** `(forwarder ELF, RSF, release 3DSX)` per edition, with source SHA, version, compiler config, PAK build ID and hash manifest.
2. Packager release CI downloads/supplies **only vetted tagged game artifacts** for bundling, verifies hashes against release records, and archives license/source notices. No automatic live fetch at user runtime.
3. Packager CI compiles/tests Rust core + GUI + CLI on OS matrix, packages per-platform pinned makerom/bannertool, bundles selected game payload and generic art.
4. Test external tools with a **synthetic legal ROM-data fixture** and a generic forwarder: run bannertool/makerom, independently extract & validate CIA.
5. Generate SBOM, `THIRD_PARTY_LICENSES.md`, application source tarball / source links, checksums and signatures as appropriate.
6. Install/launch smoke tests on accessible Old 3DS with Luma. Real ROM test vectors are local/CI-private only, never uploaded to public CI logs or artifact services.
7. Publish downloads and documentation that **do not** include any original game assets, game `.pak` or personalized CIA.

## Dependency and license review

- `makerom` source: https://github.com/3DSGuy/Project_CTR/tree/master/makerom — MIT; check bundled transitive source and tool binaries when building.
- `bannertool`: https://github.com/diasurgical/bannertool — MIT.
- Kohjoh/Sinjoh repositories: GPLv3 at baseline. If source code or derived modules are reused, comply with GPLv3 obligations. For a combined distributed tool with code derived from current builders, safest route is GPLv3-compatible licensing with source availability and attributions; consult project owners if considering a different distribution model.
- Silvestris fonts and assets: include their own permitted notices from `crates/silvestris-fonts/fonts/manifest.json`; don't export/copy font files independently outside the application bundle. See Silvestris source licensing before adopting.
- Nintendo game logos, icons, music, images, NSBMD models, textures are **never bundled**, including as 'test snapshots', reference PNGs or examples in Markdown. App creates them locally from verified user ROM.
- Personal processing of legitimately obtained ROMs is not blanket legal permission in every jurisdiction. State only the narrow project policy: no Nintendo copyrighted game assets are distributed by this project; local-generated output is user's responsibility.

## Threat model

**Input:** untrusted `.nds` and output directory names; possible deliberate corruption/malformed FNT/FAT/NARC/SMDH/3D model. **Assets:** bundled signed or hash-checked makerom/bannertool, ELF/RSF/3DSX, generic art. **Risk:** out-of-bounds allocations/reads, path traversal from extracted names, writing outside output destination, command injection, running tampered executables, partial SD corruption, leaking private ROM data in debug artifacts/logs.

Controls:

- Bounded readers with overflow-checked offsets and a whitelist of valid formats/versions. Fuzz `NDS banner`, FAT/FNT, NARC and each model decoder.
- Never extract to absolute or parent-relative paths taken from untrusted NitroFS names; the default fast pack writer needs no intermediary file writes.
- Canonicalize and check all output destinations; avoid symlinks/reparse point escapes; safe overwrite policy; create temp files with controlled permissions.
- Launch bundled binaries by exact verified paths, no shell; pass small, validated, ASCII temp paths where third-party tool Unicode support is uncertain; include tool stderr only after scrubbing private paths if bug reporting.
- Rehash profile binaries and tools before use; no automatic network downloads, telemetry, cloud services, ROM hashes sent to remote APIs, or unexplained user home folder scanning.
- Cancel/rollback ensures corrupted `.pak` or CIA cannot replace prior working artifacts.
- No custom DRM, console identifiers or Nintendo cryptographic keys. This workflow produces ordinary homebrew CIAs via the established public makerom path; require Luma/homebrew-capable hardware.

## Reproducibility

- Source ROM SHA-1 is the compatibility selector. Binary tools and package resources use SHA-256.
- Fix title-scene recipe version/frame; stable palette, fixed-point math and crop. Consider output hashes deterministic per OS/tool bundle, then test whether bytes match across OS (timestamps/non-deterministic tool sections may need controls).
- If native makerom outputs contain time-varying data or host-specific ordering, document non-reproducible fields and establish normalized equivalence comparison before claiming bit-for-bit reproducibility.
- Log `manifest.toml` version, packaged forwarder and 3DSX hashes, selected art mode, scene recipe version and output hashes in `gamepack-build.json`; avoid exposing source user path in this manifest.

## Upgrade/rollback behavior

- Application updates should include compatible game release bundles or deliberately support multiple pinned game versions. Never silently substitute a newer 3DSX with an older pack builder.
- Generic and personalized forwarders share titles; users installing personalized one over generic may need HOME Menu cache refresh; document method tested on device, don't speculate that one reboot always fixes it.
- No migrations or deletes of game save files. On incompatible prior generated `.pak`, ask before replacing generated data.
