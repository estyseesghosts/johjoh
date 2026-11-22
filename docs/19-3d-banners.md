# Animated 3D HOME Menu banners

With Original art (and no `--title-image`), the forwarder CIA's banner is a
real 3D scene: the title screen's legendary, with its own model, textures and
idle animation from your ROM, turning on the HOME Menu's upper screen in front
of the game's logo. This implements the roadmap in `docs/14`, steps R3 and R4.
It does not change the title ID, the forwarder or the `.pak`.

> **Status (2026-11-21): these banners crash the HOME Menu on hardware.** All
> three (Ho-Oh, Lugia and Giratina) crash it as soon as their title is
> highlighted. Every CGFX name lookup resolves correctly (each DICT was
> checked), and the CGFX inside each CIA is the one generated. Bisection CIAs
> (the tested reference CGFX through johjoh's packaging, and Platinum with one
> difference at a time) are being tried on a console. Until that is resolved,
> treat the 3D banner as broken.

```text
johjoh render-banner ROM --out DIR   # DIR/<game>-banner.cgfx + a preview sheet
```

The preview is johjoh's own CPU approximation of how the HOME Menu frames the
banner. It is not the 3DS's renderer.

## What each banner contains

| Game | Model (title archive members) | Kept | Behind | In front |
|---|---|---|---|---|
| HeartGold | Ho-Oh, `a/0/4/6` 25 (NSBMD) + 26 (NSBCA) | materials `h_*` (the sky and clouds are left out) | the title screen's sun glow (upper BG3), faded | the logo (upper BG2) |
| SoulSilver | Lugia, `a/0/4/6` 20 + 21 | materials `lugia8:*` (the sea is left out) | the title screen's water glow (upper BG3), faded | the logo |
| Platinum | Giratina, `demo/title/titledemo.narc` 1 + 2 | all | nothing | the logo |

The logo is cropped to its visible pixels and scaled to 64 px high, at one
texel per screen pixel. It sits just above the HOME Menu's lower bar.

## How it is made (`crates/johjoh-art/src/banner3d`, `cgfx`)

1. **`nitro.rs`** reads the NSBMD (render commands, materials and their
   DS light colours, textures) and the NSBCA joint animation.
2. **`parts.rs`** runs the render commands. Every vertex is bound to one
   matrix-stack entry, and each entry's matrix is recorded for every frame.
   NitroSystem skinning (which Ho-Oh and Lugia use) blends into its own entry.
3. **`scene.rs`** places the model and builds the scene:
   - It groups the triangles into parts of at most 7 joints.
   - It keys the animation every `key_step` frames.
   - Optionally, it bakes the DS lighting into shade bands (below).
4. **`cgfx/`** writes the CGFX with the fixes the HOME Menu needs:
   - unlit combiners, and BLEND materials marked translucent;
   - billboarded cards;
   - RGBA4 textures and looping curves.
5. bannertool makes the `.bnr` with `makebanner -ci banner.cgfx`.

The pipeline is the one from Sinjoh's `pokeplatinum-3ds/tools/banner3d`,
tested on a New 3DS XL in October 2026. A test checks that johjoh reproduces
that tested Platinum banner byte for byte
(`banner3d::tests::platinum_matches_tested_banner`). It needs local files, so
it skips unless they are set:

- `JOHJOH_PLATINUM_ROM`;
- `JOHJOH_BANNER3D_ART`, pointing to that repo's `tools/banner3d/art`.

### Differences from the tested banner

These are the changes from the hardware-tested reference. Each one needs a
hardware check:

- **The model turns with the HOME Menu's spin.** The reference
  counter-rotates it to hold it still; johjoh drops the counter-rotation.
- **HG/SS keep only the legendary's own materials** and prune the joints that
  only the rest of the model used.
- **Ho-Oh is sized by its animated poses.** Its animation scales it about 30×
  down from the bind pose. Joints the animation holds still keep their first
  animated pose.
- **Lugia gets baked shading.** Its textures are near-white; on the DS its
  form comes from lighting, and the tested materials are unlit. Each material
  is split into up to 4 bands by face normal against a light from straight
  above. Each band's material colour is the DS response
  `emission + ambient + diffuse·(0.45 + 0.75·n·l)`. This stays within the
  tested combiner (texture × material colour). Ho-Oh is left unlit: its
  textures carry its colour, and the 15 extra materials would not fit.
- **The logo and glow come from the ROM** (the reference uses its own art).

## Limits

- **Size.** CGFX is at most 0x80000 bytes; materials cost about 2.7 KB each.
  The largest banner proven on hardware was about 431 KB.

  | Game | CGFX size | Key step |
  |---|---|---|
  | HeartGold | 437 KB | 6 |
  | SoulSilver | 425 KB | 4 |
  | Platinum | 279 KB | 4 |

  A banner over the limit is an error; johjoh never silently falls back.
- **The HOME Menu caches banners per title ID.** To see a new banner, delete
  the old forwarder first, or reinstall it.
- **`--title-image` keeps a static banner** (your picture), as before.
  `--art programmer` keeps the ports' own static banner.

## Licensing

- **pycgfx.** The CGFX writer (`cgfx/`) follows
  [skyfloogle/pycgfx](https://github.com/skyfloogle/pycgfx) (commit `1f78850`)
  closely: its object layout, serializer and output. pycgfx is MIT-licensed
  (Copyright (c) 2025 Floogle; its licence file was added in `6c2e0cd`). The
  licence ships as `licenses/pycgfx-LICENSE.txt`; see `THIRD_PARTY.md`.
- **pokeplatinum-3ds.** The scene and parts code is ported from
  pokeplatinum-3ds's `tools/banner3d`, which is GPL-3.0, like johjoh.
- **Built banners.** The banners themselves contain the game's model and are
  made locally from your ROM. They are never shared or committed.
