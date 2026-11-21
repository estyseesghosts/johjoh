# Mandatory static title-screen composition engine

> **Status (2026-11-21):** implemented. See `docs/18-title-scene-evidence.md` for the renderer, the per-game SceneEvidence and what remains unverified.

## Requirement and definition

**Full original-game composition is in the first functional release.** A frame must be assembled using **graphics/models and animation state read from the user's verified ROM**, not pre-rendered Nintendo assets in the app and not a guessed visual approximation. The first release produces **one static 3DS upper-screen banner** per game. Still scenes **include a 3D legendary model rendering** baked into the 256×128 image if the selected source frame includes one. This is not yet a live 3DS CGFX model/banner.

A Nintendo DS title scene can contain background/screen maps, palette animation, 2D layers, affine transformations, sprite/OAM effects, polygonal models, texture and skeletal animation, blending/alpha, brightness and text. It is **not** equivalent to decoding a single NARC image. Implement exactly enough scene execution to render a documented representative title frame for HG, SS and Pt. Treat original decomp source as the best reference for resource indices, frame timeline, projection, layer order and shading. A separate test harness (user-supplied ROM + local emulator captures) is needed to verify fidelity.

## Stage A — build a resource graph

From the verified game ROM, discover the title NARC by the game-specific known path. Implement a bounded NARC reader with full magic/section/size checks and member-level byte slices. For each member, identify and decode supported Nintendo formats by magic, not by guessed extension: `NCLR`/`RLCN` palettes, `NCGR`/`RGCN` character graphics, `NSCR`/`RCSN` tile maps, `NCER`/`RECN` cells, `NANR`/`RNAN` cell animations, `NSBMD` models, `NSBTX` textures, and relevant `NSBCA` / `NSBTA` / `NSBTP` animation resources, based on **actually observed member signatures**. Some members may be compressed or have custom wrappers; inspect before assuming a decoder.

Every decoded member should have: NARC path, member index, raw magic, expected length, dimensional metadata, palette references, optional animation tracks, and a decoder test. Generate an internal text manifest of discoveries; print only member names/types/sizes in normal logs, never extracted copyrighted images.

## Stage B — a title-scene interpreter, not a generic emulator

Represent a `SceneRecipe` with source resource references, selected title frame/tick, camera position/rotation/projection, 2D background scroll/priority, alpha/blend/effects, animation tracks, and crop rules. Code should express scene logic; don't require hardcoded screenshots. Use source decomp functions to derive these parameters, and document source function/line/commit where learned. Distinguish observed facts from implementation hypotheses.

Proposed render path:

```text
ROM title NARC ───► member decoders ───► 2D tilemap layers + 3D model/texture/animations
                                          │
scene recipe ─────► frame/timeline ───────┤
                                          ▼
                            deterministic scene compositor
                                    │         │
                               RGBA 256x192   audit/layer dump
                                    │
                          256x128 banner crop/reframe
                                    │
                               bannertool makebanner
```

For the v1 still, a minimal **CPU renderer** for title-only 3D may be practical and deterministic across platforms, but only after confirming DS texture decoding, vertex commands, joints, transforms, projection, lighting, alpha and ordering. Alternatively a small portable GPU renderer is acceptable, **provided** it runs headless from CLI on every OS, yields deterministic comparable outputs, and does not require GPU features absent on target machines. Do not reuse the GPUI renderer as game-asset decoder or tie headless CLI to a display server.

### Rendering invariants

- First render full DS **top 256×192** at native source resolution; use the same palette state and model frame as reference, not an arbitrary time/pose.
- Composite correct BG priorities, transparency, tile flips, palette rows, layer scroll, sprite order and 3D/2D mix. Preserve alpha and mode-specific blending; capture audits for each layer separately.
- Choose and document a **specific stable representative frame** per game based on reference captures (frame relative to title-state entry, not relative to emulator boot). Frame must show the intended original title logo, background, and signature legendary without obscuring important elements.
- Convert to **256×128** for the existing bannertool static-image path. Crop/recompose intentionally: select a top-screen crop window or position layers to keep the logo and legendary; do not vertically squash a 256×192 image. Validate actual banner displays inside the 3DS upper-screen banner presentation.
- Preserve palette/indexed data until layer composition when necessary; early RGB conversion can break palette animation, transparency or 5-bit blending parity.
- Export optional debug `title-layers/*.png`, `title-source-256x192.png`, `title-banner-256x128.png`, `title-recipe.json` only for explicit local debugging. Never commit or distribute outputs.

## Stage C — reverse-engineer and freeze the scene recipe

For each game:

1. Identify title entry state, scene initialization, NARC load site, resource binding and the 3D model draw function in the corresponding decomp (`pret/pokeheartgold` for HGSS; `pret/pokeplatinum` for Pt). **Pin source commit**, since upstream symbol names and code evolve.
2. Instrument the existing port or local melonDS to capture **actual title-state elapsed frames**, top-frame RGB capture and layer/graphics state at selected candidate frames. Local game ROM remains on developer machine.
3. Make a resource inventory with **member indices checked against that exact verified ROM**. Resource indexes from community docs are a lead, not the final mapping contract.
4. Build a minimal first render: background, title logo, one fully rendered legendary pose, foreground and palette effects.
5. Compare at full 256×192 against reference from the same ROM and frame; identify whether mismatches originate in texture decoding, depth, layer placement, lighting, palette phase or crop.
6. Add aspect-ratio crop framing test at 256×128 and a real 3DS HOME Menu capture check; use same output in preview and final CIA.
7. Freeze a versioned `SceneRecipe` keyed by **game + supported ROM hash + composer algorithm version**. No silent fallback to generic title art if an unsupported source member appears; error clearly and leave output uncommitted.

## Pixel parity targets

Do not promise exact pixel equality before reference capture/DS pipeline analysis. Specify strict objective gates:

- Geometry: logo bounding box, legendary silhouette/pose, horizon/halo placement and crop must match reference to agreed tolerances (start within ±1 native pixel for flat layers).
- Colors: 5-bit channel compare (rather than 8-bit screenshot gamma differences) for flat 2D portions; audit 3D shading separately.
- Image comparison: computed error maps, counts of differing pixels by layer, structural similarity for final composed frame, and manual review on real 3DS. **Explicitly set numeric thresholds only after baseline capture**, and record in the repo.
- No missing model/textures, skipped layers, half-rendered effects, wrong edition/logo, unjustified blur or aspect distortion.
- Cross-platform output hashes: identical fixed-scene RGBA on Windows/Linux/macOS where possible; otherwise demonstrate bounded deviations and deterministic artifacts per pinned target.

## Advanced optional override

For debugging, permit `--title-image /path/to/my-local-capture.png` to substitute a user-provided 256×192 or 256×128 image **only when the user explicitly requests it**, and mark build manifest `art_origin=user_override`. This is never used to satisfy automated compositor acceptance or default original artwork mode.

## Risk register / spikes

- Unknown compressed NARC members or DS graphics edge cases ⇒ decoder spikes against synthetic fixtures and one local verified ROM.
- Scene timing linked to game scripts rather than assets ⇒ trace port/decomp state machine and store exact reference tick.
- 3D model formats and texture animation complexity ⇒ prioritize a title-only renderer; if exact 3D frame is impractical, postpone v1 release rather than silently ship approximation.
- Transparent 2D-over-3D compositing and per-line palette/brightness ⇒ screenshot + layer-probe parity tests.
- 256×128 format must fit legibility expectations ⇒ design measured crop and device preview, not a generic resize.

## Relevant technical references

- https://ds-pokemon-hacking.github.io/docs/generation-iv/resources/hgss-file_structure/
- https://ds-pokemon-hacking.github.io/docs/generation-iv/resources/sprite_locations/hgss-sprite_locations/
- https://ds-pokemon-hacking.github.io/docs/generation-iv/resources/sprite_locations/pt-sprite_locations/
- https://github.com/pret/pokeheartgold
- https://github.com/pret/pokeplatinum/blob/main/docs/3d_rendering.md
