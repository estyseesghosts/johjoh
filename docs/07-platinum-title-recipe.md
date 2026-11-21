# Platinum: static title composition with ROM-derived Giratina

> **Status (2026-11-21):** implemented. See `docs/18-title-scene-evidence.md` for the renderer, the per-game SceneEvidence and what remains unverified.

## Verified title resource path and model relationship

The Platinum title data is the named NitroFS file `demo/title/titledemo.narc`, contrasted with HGSS's `/a/0/4/6`. The DS Pokémon Hacking Platinum resource guide and Project Pokémon Platinum internal file list identify this path. The `pret/pokeplatinum` 3D rendering guide explicitly demonstrates loading the **title-screen Giratina model** using `NARC_INDEX_DEMO__TITLE__TITLEDEMO`:

- NARC **member 1**: Giratina model (`Easy3DModel_LoadFrom(..., narc, 1, ...)`).
- NARC **member 2**: model animation (`Easy3DAnim_LoadFrom(..., narc, 2, ...)`).
- NARC **member 0**: texture animation (`Easy3DAnim_LoadFrom(..., narc, 0, ...)`).

This is unusually useful direct evidence of how Platinum binds its main animated title model. It **does not** fully specify the logo, screen layers, final camera, palette, lighting and selected pose; those must be traced separately.

Sources:
- https://github.com/pret/pokeplatinum/blob/main/docs/3d_rendering.md
- https://ds-pokemon-hacking.github.io/docs/generation-iv/resources/sprite_locations/pt-sprite_locations/#title-screen-graphics
- https://projectpokemon.org/rawdb/platinum/
- https://projectpokemon.org/rawdb/platinum/narc.php

## Reconstructing the full title frame

1. Input must verify as Platinum **USA Rev 0 or Rev 1**. Inspect actual NitroFS file paths and title NARC member counts for each, do not presume all member offsets are identical across revisions despite nominal same game.
2. Decode the NARC, inventory each member's magic/length/substructures, and compare Rev 0/1 hashes/typed resource graphs. A single recipe can be shared only when equivalent; otherwise add revision-specific resources or recipe parameters.
3. Decode Giratina's NSBMD (and embedded/separate textures), animation member 2 and texture animation member 0. Establish animation interpolation and fixed-point transforms from the model runtime. Note that source documentation's snippet is an API *example*, not necessarily the exact title-screen time sequence.
4. Trace Platinum's actual title-screen scene setup in the pinned `pret/pokeplatinum` tree: title source/overlay, camera, model transform, animation tick handling, background layers, logo tilemaps, alpha blending, priority and fade effects. Record the exact source file/line/commit for each scene parameter.
5. Identify a fixed title-state frame with title/logo readable and Giratina visibly representative. Reproduce this frame without injecting a rendered screenshot.
6. Render native top screen 256×192 with color/alpha fidelity, then create a distinct 256×128 crop/composition that retains both the original logo and Giratina. Real upper-screen banner preview must show both elements without distortion.
7. Lock recipe version and reference frame with local-only golden capture. Validate both Platinum revisions and document any unavoidable version-specific color/material differences.

## 3D still renderer requirements

- Parse/validate NSBMD model/material/texture hierarchy, weight/joint usage as actually encountered, display list commands and vertex attributes.
- Decode Nitro texture formats needed by the selected model, including palettes, transparency and material parameters. Characterize exact texture address/tile order and GPU filtering.
- Apply model animation (member 2) and texture animation (member 0) at the selected tick with the original fixed-point timing rules; camera must match reference scene.
- Depth, polygon order, backface culling, lighting and alpha blending must be close enough to reference to avoid visibly incorrect Giratina.
- Render in a headless library independent of GPUI. Prefer a deterministic narrowly scoped software renderer for the still; if a GPU backend is selected, prove reproducibility/headless Windows/Linux/macOS and supply a reference CPU path for tests.

## Useful development spikes

**Spike P1 — source graph:** parse NARC, identify 0/1/2 and all other members, generate a non-image `platinum-title-members.json` with sizes, resources and relationships. Validate against both revisions. No title art shipped.

**Spike P2 — Giratina-only:** a test tool renders model at configured title frame into a private 256×192 image, with alternate view/camera for debugging. Confirm tex animation/motion against independent reference.

**Spike P3 — complete title:** recover all flat/tilemap/foreground sources; layer with 3D; compare frame and crop. No generic art substitution.

**Spike P4 — CIA:** feed image through bundled bannertool; inspect preinstall with an independent banner reader; confirm real HOME Menu after installed forwarder.

## Platinum-specific acceptance

- Both supported hashes generate correct `.pak` and a personalized Sinjoh forwarder.
- Banner includes **Giratina from the user's ROM**, title logo, relevant background/effects and documented frame pose.
- Correct game title, publisher and original NDS icon (not a Sinjoh lettermark) in SMDH.
- Same 3DS title ID and forwarder path as the generic Sinjoh version; upgrade/reinstall behavior tested with both artwork modes.
- No uploaded/downloaded copyrighted assets, no hardcoded reference screenshots in the build.

## Additional references

- https://github.com/pret/pokeplatinum
- https://ds-pokemon-hacking.github.io/docs/generation-iv/resources/hgss-file_structure/
- https://3dbrew.org/wiki/CBMD
