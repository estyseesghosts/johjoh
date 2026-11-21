# Unified Kohjoh + Sinjoh Game Packager — implementation plan

**Plan baseline:** 2026-11-21. **Status:** engineering specification; no implementation claimed.

## Executive decision

Create one offline-first, self-contained Rust desktop application and CLI that (1) verifies the user's Pokémon HeartGold, SoulSilver, or Platinum NDS ROM; (2) builds **the exact current per-game `*.pak` format**; (3) generates a **personalized HOME Menu forwarder CIA** whose icon, localized title, publisher, and **fully composed static title-screen artwork** are derived solely from that verified local ROM; (4) optionally generates the existing **programmer-art forwarder CIA**, including **ROM-free generic CIA generation**; and (5) stages ready-to-copy SD-card folders and bundled compatible 3DSX programs. No devkitPro, Python, makerom installation, bannertool installation, internet connection, or source checkout for end users.

**GUI:** native GPUI + the user's `silvestris` library; no egui. Four Silvestris appearances are supported; initial UI defaults to Aqua Light unless user preferences say otherwise. The one-window interface is intentionally sparse. The CLI and GUI use a single Rust core and identical validation/packaging code.

**Packager tooling:** ship pinned, legally redistributable **prebuilt `makerom` and `bannertool`** per supported desktop target, with licensing notices and checksums. Ship **precompiled forwarder ELFs and matching game 3DSX files** from the two port release pipelines. The end-user must **never** be asked to compile a forwarder or install a Nintendo SDK.

**Scope:** **forwarder CIAs only**. The CIA installs a HOME Menu shortcut that launches the SD-card `.3dsx` through Luma3DS `hb:ldr`. Game data `.pak` is stored under the existing `sdmc:/3ds/...` path. **No self-contained native game CIAs**, no ROM embedded in CIA, no attempt to turn the forwarder into an executable port, no emulator dependency, no Nintendo assets in the public release.

## Non-negotiable release gate

Personalized CIA generation **must contain a static, fully composed original-game title-screen scene, including the legendary's rendered 3D appearance where it is part of the reference frame**. A logo pasted onto an approximate gradient, a generic screenshot supplied by the project, or an empty banner is **not an acceptable final fallback**. The title composer must be deterministic, consume the user's owned ROM, and pass documented image-comparison tests for **all three games**. A user-supplied screenshot may exist as an *explicit advanced override*, not as the implementation of the required automatic compositor.

The CIA's **static** upper-screen banner is the v1 deliverable. Native animated 3DS CGFX banners with 3D Ho-Oh/Lugia/Giratina animation are a separate roadmap milestone, not a v1 dependency. The original NDS icon is static in a 3DS SMDH; future DSi animation support cannot simply copy the NDS animation tokens into SMDH.

## Documents (read in order)

| File | Purpose |
|---|---|
| `01-current-repos-and-contracts.md` | Repo SHA snapshot, existing forwarder/PAK paths, compatibility rules |
| `02-architecture-and-rust-api.md` | Workspace, crate boundaries, types, state machine, error handling |
| `03-rom-validation-and-pak.md` | Verified ROMs, streaming extraction, overlay preservation, bitwise compatibility |
| `04-icons-localization-and-smdh.md` | NDS banner parsing, icon conversion, true localized metadata |
| `05-title-composition-core.md` | Mandatory native title scene composition architecture and render verification |
| `06-hgss-title-recipes.md` | HeartGold/SoulSilver resource IDs, title-scene recipes, acceptance |
| `07-platinum-title-recipe.md` | Platinum title-scene NARC/Giratina model workflow |
| `08-cia-build-and-tool-bundling.md` | Bundled makerom/bannertool, forwarder identity, RSF, output validation |
| `09-cli-and-sd-outputs.md` | CLI grammar, workflow variants, staging and safety |
| `10-gpui-silvestris-gui.md` | Minimalist GUI design with current Silvestris entry points, threading |
| `11-release-security-and-licensing.md` | Native release packaging, offline guarantees, notices and reproducibility |
| `12-validation-test-matrix.md` | Cross-platform, hardware, format and visual golden testing |
| `13-milestones-and-issue-backlog.md` | Dependency-ordered, file-level actionable work packages |
| `14-animated-banner-roadmap.md` | Future animated native 3DS CGFX banners/models, out-of-scope boundaries |
| `15-sources-and-unknowns.md` | Verified references, unverified assumptions and investigation checkpoints |
| `16-agent-kickoff.md` | Practical execution instructions for coding agents |

## Definition of done for v1

1. Clean Windows, Linux, and macOS computers can run **both** GUI and CLI without downloading devkitPro, installing Python, or installing makerom/bannertool; Windows is the initial validated consumer platform, with all three required for v1 release.
2. Input ROMs are positively identified: HeartGold USA, SoulSilver USA, Platinum USA Rev 0 and Rev 1; unsupported ROMs are rejected without side effects.
3. `.pak` outputs are **byte-for-byte identical** to their respective current trusted Python builders on the same verified input and manifest order, OR compatibility deviations are explicitly understood, approved and proven to be accepted by the game code. Initial target is exact identity.
4. Each personalized CIA has a correct original NDS icon (visually matching under documented scaling), language-appropriate title and publisher, **correct static composed title-screen banner** with a Ho-Oh, Lugia or Giratina representation from the user's ROM, matching a fixed reference state.
5. Each generic CIA can be built without a ROM and uses only redistributable, project-owned programmer artwork.
6. Existing title IDs, installed title identity, launch paths, Luma forwarder behavior, save handling, and 3DSX/PAK compatibility remain unchanged.
7. Complete packages include correct `/3ds/` and `/cias/` structure, release-matched `.3dsx` binaries, `.pak`, optional manifests, and `.cia`. Staging never overwrites saves.
8. Generated CIA inspection tests pass; Kohjoh HG, Kohjoh SS, and Sinjoh Pt launch on real Old 3DS hardware from HOME Menu. Visual inspection covers banner rendering and cached-icons/reinstall behavior.
9. No commercial icon, screenshot, render, or proprietary ROM data is shipped in binaries, tests, repository history or release downloads. Public test fixtures are synthetic.

## Suggested first integration strategy

1. Keep current Python builders as independent **test oracles** during migration. Do not immediately replace or remove them.
2. Build and validate the format-only Rust CLI before touching visuals.
3. Implement scene reconstruction for all three editions **before** declaring personalized support finished.
4. Add the bundled CIA builder and Silvestris GUI on top of stable core APIs.
5. Publish a release only once the static title-composition and hardware gates pass. Support a generic-only internal developer preview if needed, clearly labelled as incomplete.

## Compatibility identifiers at baseline

- Kohjoh HeartGold forwarder UniqueId `0xD7101`, product code `CTR-H-KJGH`, target `sdmc:/3ds/kohjoh-gold.3dsx`.
- Kohjoh SoulSilver forwarder UniqueId `0xD7102`, product code `CTR-H-KJSH`, target `sdmc:/3ds/kohjoh-silver.3dsx`.
- Sinjoh Platinum forwarder UniqueId `0xD7103`, product code `CTR-H-SNJH`, target `sdmc:/3ds/sinjoh-platinum.3dsx`.
- NDS ROM assets are **local user data**, even if embedded in locally built SMDH/banner/CIA. Do not distribute personalized outputs.

