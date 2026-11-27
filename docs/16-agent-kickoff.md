> **Historical design note.** `docs/20-appliance-ui.md` is normative for this pass. Programmer art, packaging modes, bundled runtime `.3dsx` files and theme/mode choices described below no longer exist; see `docs/09` and `docs/17` for the current CLI and release contract.

# Coding-agent kickoff: concrete starting sequence and guardrails

## Agent prompt

> Implement the unified Rust Kohjoh/Sinjoh game packager from the adjacent Markdown design documents. The deliverable is a self-contained offline cross-platform CLI and minimalist GPUI+Silvestris desktop GUI. Supports HeartGold, SoulSilver and Platinum. Keeps existing exact game `.pak` format, existing Luma forwarder ELF/RSF identity/paths and supports programmer-art or ROM-personalized CIA. Uses **bundled precompiled makerom and bannertool**, never devkitPro or Python at end-user runtime. **Full static original title-screen scene composition is mandatory at launch**, including a still render of each game’s ROM-derived legendary model. Static 3DS banner in v1; native animated CGFX banner is roadmap. **No self-contained native CIA; forwarders only.** Preserve offline privacy; do not commit game art, ROMs, PAKs, original-art CIAs or screenshots. Implement in dependency order, test with public synthetic data and private local owned-ROM parity. Read `00-README.md` through `15-sources-and-unknowns.md` before editing.

## Repository preparation

1. Check the latest commits for Kohjoh/Sinjoh/Silvestris, compare them with baseline SHAs in `01`; update the assumptions file before coding.
2. Create `gamepack` workspace, lock toolchain and dependencies; use Rust version and GPUI revision compatible with **current Silvestris**, not generic GPUI/egui examples.
3. Set up synthetic test fixtures and sanitizer/fuzz target for binary parsing. Add license/provenance checks to CI early.
4. Get exact local canonical outputs from both current Python packers for all supported ROMs; keep results off Git and public CI. Record only checksum/metadata as acceptable in repository and confirm privacy policy.
5. Audit the actual game title source from pret and current port patches before writing scene recipe member IDs/positions. The HGSS 6_ member map and Platinum Giratina 0/1/2 are **starting leads**, not the complete composition.

## Workstream partitions (parallelizable after contracts)

**Agent A — ROM/PAK:** `gamepack-rom` + `gamepack-pak`, parity test harness. Ship when all four ROM pack hashes match trusted Python and HGSS overlays are preserved. Owns safe reader and NARC API.

**Agent B — title scenes:** `gamepack-art` parsers and 2D/3D compositor plus three game recipes. Must build against Agent A's bounded ROM/NARC reader. Local reference captures only; no copyrighted fixture check-in. Critical release blocker.

**Agent C — 3DS packaging:** `gamepack-ctr`, SMDH writer, bundled makerom/bannertool, profile/ELF/RSF validation, CIA inspector. Integrate compositor outputs via `ComposedScene` contract. Preserve title IDs exactly.

**Agent D — UX/distribution:** `gamepack-core` staging/orchestrator, CLI, GPUI+Silvestris GUI, resource embedding/locating, CI native packaging, clean machine tests. Does not invent an alternative .pak format or separate art/CLI code path.

Agents should agree typed Rust interfaces and resource manifest schema before writing parallel implementations. Avoid concurrent edits of `Cargo.toml`/`Cargo.lock` without coordination.

## Week-zero technical spikes (completion-based, no time promises)

- **Spike 0:** Rust packer emits exact output for at least one game using synthetic fixture, then all verified ROMs locally.
- **Spike 1:** bundled tools create a generic forwarder CIA on a Windows end-user VM with no DKP or Python. Inspect its title ID/icons and successfully launch on O3DS.
- **Spike 2:** first user-derived original icon + 16 SMDH locales, pixel-accurate preview.
- **Spike 3:** original HG title frame with 2D halo/logo and correctly animated/posed **still Ho-Oh** from source ROM; verify against original DS capture. Repeat for SS and Pt.
- **Spike 4:** complete end-to-end original-art CIA and SD bundle, hardware preview/launch, then GPUI GUI wiring.

## Quality gates by PR

- Unit and integration tests run without Nintendo assets (`cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings` after workspace builds).
- Changes to a binary parser require a negative/malformed fixture and no arbitrary filesystem writes.
- Changes to game-specific resource mapping require exact source evidence (decomp symbol/source commit + NARC member) and a local verified-ROM reference check.
- Changes to title image rendering require a before/after pixel/audit comparison and crop preview. Do not accept a simplistic fake model, logo-only banner or a downloaded screenshot as satisfying composition.
- Changes to makerom/bannertool binding require a manifest hash change, compatible license notice, CI smoke test and independent CIA inspection.
- Changes to UI require GPUI+Silvestris (no egui), no main-thread heavy processing, keyboard/dark/light tests and a clean machine check.
- Changes to product behavior cannot rename app target or game data paths, change title IDs, erase saves or silently alter supported ROM set.

## Release instructions

- Build pinned precompiled tools and forwarder ELF/3DSX from auditable source; use a release manifest with hashes and versions.
- Run exact `.pak` parity locally for all supported images. Run full original title composition and CIA generation locally for HG, SS, Pt Rev0/Rev1. Record signatures/metrics without uploading artwork.
- Test both generic and personalized forwarder installations on physical Old 3DS, including app launch, missing-3DSX errors, HB loader state restore, and icon/banner cache/reinstall behavior.
- Test Windows, Linux, macOS desktop build and offline runtime on clean machines.
- Publish only packager, redistributable generic art, precompiled homebrew ELF/3DSX, makerom/bannertool, notices, source code and checksums. No private ROMs/art/PAKs/generated personalized CIA.
- Document `forwarder CIA` explicitly; require matching SD game files; do not promise a one-file native game installation.

## Non-goals / do not implement under this plan

1. Native self-contained `.cia` with embedded `*.pak` or retail save archive.
2. A game engine rewrite, Pokémon emulation runtime or using an emulator as end-user dependency.
3. Downloading copyrighted assets from web or bundling extracted original game assets to pre-render banner previews.
4. `egui`, web frontend or Electron/Tauri GUI in place of required GPUI + Silvestris.
5. Requiring end users to install Python, devkitPro, ARM compiler, makerom or bannertool separately.
6. Animated 3DS CGFX/legendary banner in v1; implement static fully composed title art, then roadmap animation.
7. Changing existing HG/SS/Pt accepted hashes, pack format version or forwarder title IDs just to make the first prototype easier.

## Handoff evidence checklist

For each milestone, publish in PR description: files changed; documented compatibility contracts; test commands and results; local/private ROM tests performed (metadata only); current known gaps; precise next dependency. Do not mark feature complete based on a compiled binary alone.
