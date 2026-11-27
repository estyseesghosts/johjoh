> **Historical design note.** `docs/20-appliance-ui.md` is normative for this pass. Programmer art, packaging modes, bundled runtime `.3dsx` files and theme/mode choices described below no longer exist; see `docs/09` and `docs/17` for the current CLI and release contract.

# HeartGold and SoulSilver: static title composition recipes

> **Status (2026-11-21):** implemented. See `docs/18-title-scene-evidence.md` for the renderer, the per-game SceneEvidence and what remains unverified.

## Sources and evidence level

The HGSS title graphics are identified at NitroFS `/a/0/4/6` (the named counterpart of `/demo/title/titledemo.narc`). The DS Pokémon Hacking **HGSS Sprite Locations** table explicitly lists relevant numbered archive members for the US ROMs, and has an important note about a dynamically blended HeartGold palette. See https://ds-pokemon-hacking.github.io/docs/generation-iv/resources/sprite_locations/hgss-sprite_locations/#title-screen-graphics . **This is a resource map, not a complete title-scene rendering algorithm**. Inspect the actual archive and decompiled title state machine before finalizing projections, animation poses, palette phase or layer order.

The player-provided verified US HeartGold and SoulSilver images are the only source of these Nintendo assets. No full color images of Ho-Oh, Lugia, original logos, screenshots, extracted textures or converted models belong in source/release bundles.

## Member inventory: source leads, to validate against local ROM

| Element | NARC member(s) from HGSS resource index | Render use |
|---|---|---|
| Shared title logo screen map | `6_0` | Tile arrangement, map attrs; verify references |
| SoulSilver logo graphics | `6_1` | Image/tiles |
| SoulSilver logo palette | `6_2` | Colors; possibly shared for halo |
| HeartGold logo graphics | `6_3` | Image/tiles |
| HeartGold logo palette | `6_4` | Colors, dynamic blending region |
| Developed by Game Freak image | `6_15` | Footer foreground |
| Developed by Game Freak screen map | `6_17` | Footer positioning |
| HeartGold halo image | `6_34` | Background layer |
| HeartGold halo screen map | `6_35` | Background arrangement |
| SoulSilver halo image | `6_36` | Background layer |
| SoulSilver halo screen map | `6_37` | Background arrangement |
| Lugia model | `6_20` | Render animated model at selected still frame |
| Ho-Oh model | `6_25` | Render animated model at selected still frame |

**Do not assume** that member `6_20`/`6_25` alone contains all required textures, bones and keyframe animation or that the model is in a final draw pose. Inventory every archive member and the `pret/pokeheartgold` title-loading code to discover all supporting animation resources. Files may be NSBMD/NSBTX/NSBCA/NSBTA/NSBTP or other Nitro resources; type by parsed header/magic, not by this table alone.

## HeartGold composition recipe

1. Verify game is **HeartGold USA** (`IPKE`, current SHA-1 allowlist). Load `/a/0/4/6` member inventory with checked bounds.
2. Decode HeartGold logo from `6_3` + palette `6_4` + map `6_0`; decode halo from `6_34` + `6_35` + appropriate palette references. Confirm rendered 256x192 resource map against independently decoded reference.
3. Load Ho-Oh model `6_25` and associated textures/anims from the same NARC. Trace actual model initialization, camera orientation, 3D clipping, lighting state and title-frame animation state from the upstream HeartGold source; don't assume an arbitrary front-facing pose.
4. Select a stable, visually representative original title frame, recording exact **title-state elapsed frame** and inputs. Freeze as `heartgold.title_scene.recipe.json` **containing numerical parameters and NARC references only**.
5. Render halo, 3D Ho-Oh, logo and footer with observed priorities and palette/blend state. The hardware might change layer ordering across the title animation; honor the chosen fixed frame.
6. Apply title palette animation at the **selected frame**. The resource index documents a HeartGold palette transition affecting palette rows 8–15 (indices 128–255), blending toward grey `RGB5(12,12,12)`; reported peak blend is `60/160`. Model actual source stepping and frame phase, not simply a constant tint.
7. Compose 256×192 upper screen, then choose 256×128 crop/reference framing. Show sufficient logo + Ho-Oh and recognizable halo, no squeeze or unnatural re-centering.
8. Compare on local developer PC with captured HeartGold top-screen frame, inspect per-layer deltas, produce stage-specific golden metrics and register scene recipe version.

## SoulSilver composition recipe

1. Verify **SoulSilver USA** (`IPGE`, SHA-1 allowlist). Load the same named archive but do **not** reuse HeartGold's palette/graphics/member references blindly.
2. Decode SoulSilver logo from `6_1` + `6_2` + `6_0`; halo from `6_36` + `6_37` + its palette mapping.
3. Load **Lugia** model `6_20` and its associated animation and texture members. Trace SoulSilver-specific model camera/projection and animation state.
4. Select a stable original title frame, store title-state elapsed tick in `soulsilver.title_scene.recipe.json`, and replay exactly.
5. Combine background/halo + Lugia + logo + footer with correct depth/alpha/brightness. Do not port HeartGold's palette blend to SoulSilver unless its own source code shows the same state.
6. Produce native 256×192 source and selected 256×128 banner, then verify image and HOME Menu framing.

## Required source tracing tasks

- In `pret/pokeheartgold` examine `src/title_screen.c`, associated title graphics initialization/helpers, referenced overlay source, any NARC graphics/3D data enums and render commands, and the 3DS port's title handling for known divergences. Pin pret checkout commit and Kohjoh patch stack revision. The current Kohjoh patch stack includes title code edits (e.g. `2007-Skip-discarded-field-and-title-scene-producers-while.patch`), so don't assume its optimized runtime frame = exact original NDS frame.
- Determine 3D model format, texture sourcing, animation frame quantization, palette stepping, polygon transparency, and the 3DS-compatible banner crop.
- Write a 1-page `SceneEvidence` report per game including: source symbols, NARC index mapping, chosen frame, observed layer order, projection parameters, screenshots obtained locally and known reference mismatch categories.
- In public CI, use wholly synthetic tilemaps/models matching the decoder's input types. Commercial ROM golden comparisons run only in a private/local verified-ROM test lane.

## Ship gate and anti-shortcuts

- HeartGold banner **must show the actual ROM-derived Ho-Oh model**, real logo, true scene palette/halo; SoulSilver must show ROM-derived Lugia.
- Do **not** replace the 3D model with an online sprite, unofficial art, monochrome silhouette, project-provided screenshot, screenshot cache, or text overlay.
- If an unsupported member signature breaks the renderer, fail in **original artwork** mode. Present a deliberate option to regenerate with **programmer art**, but don't silently make the personalized CIA generic.
- An exact 256×192 frame need not be embedded directly as a 3DS banner without composition: 256×128 crop is part of correctness and must be independently checked on HOME Menu.

## Golden examples to capture locally

- Four HeartGold candidate frames: early title entry, stable Ho-Oh peak pose, logo visible with halo, palette animation peak; select final canonical frame using fidelity and readability.
- Four SoulSilver candidate frames: corresponding Lugia poses and clean title composition; select final canonical frame.
- At least one additional alternate palette phase per game to prove the animation decoder (even if v1 outputs only a single selected frame).
- Validation: original emulator upper screen 256×192, `--debug-art` upper screen, banner output 256×128, 3DS installed banner screenshot, per-layer alpha/depth diagnostics.
