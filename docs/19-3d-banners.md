> **Historical design note.** `docs/20-appliance-ui.md` is normative for this pass. Programmer art, packaging modes, bundled runtime `.3dsx` files and theme/mode choices described below no longer exist; see `docs/09` and `docs/17` for the current CLI and release contract.

# Animated 3D HOME Menu banners

With Original art (and no `--title-image`), the forwarder CIA's banner is a
real 3D scene: the title screen's legendary, with its own model, textures and
idle animation from your ROM, turning on the HOME Menu's upper screen in front
of the game's logo. This implements the roadmap in `docs/14`, steps R3 and R4.
It does not change the title ID, the forwarder or the `.pak`.

> **Status (2026-11-21):** only Platinum ships a 3D banner: Giratina alone on a
> glow, with no logo (its logo card stays, fully transparent, so the scene keeps
> the hardware-tested structure). HeartGold and SoulSilver 3D banners (Ho-Oh,
> Lugia) crashed the HOME Menu on hardware, so those editions ship a flat
> banner: the game's own title-screen logo, already cut out of its background,
> centred on a transparent 256x128 picture. The Ho-Oh/Lugia code stays for
> `render-banner` experiments.

```text
johjoh render-banner ROM --out DIR   # DIR/<game>-banner.cgfx + a preview sheet
```

The preview is johjoh's own CPU approximation of how the HOME Menu frames the
banner. It is not the 3DS's renderer.

## What each banner contains

| Game | Model (title archive members) | Kept | Behind |
|---|---|---|---|
| HeartGold | Ho-Oh, `a/0/4/6` 25 (NSBMD) + 26 (NSBCA) | materials `h_*` (the sky and clouds are left out) | the title screen's sun glow (upper BG3), faded |
| SoulSilver | Lugia, `a/0/4/6` 20 + 21 | materials `lugia8:*` (the sea is left out) | the title screen's water glow (upper BG3), faded |
| Platinum | Giratina, `demo/title/titledemo.narc` 1 + 2 | all | johjoh's own soft glow (the title screen has no backdrop to use) |

### The tested layout, kept exactly

Every banner keeps the tested banner's structure; only the pixels and the
legendary differ:

- the backdrop card: a 128x64 picture, 65 units wide at (0, 0.44, -30),
  screen-facing, under the tested name `portal`;
- the logo card: the title screen's logo fitted into 224x76 (one texel per
  screen pixel), 14.9 units wide at (0, -2.46, 15), screen-facing;
- the `autorotate` counter-spin: one turn per 10 s against the HOME Menu's
  spin. In a longer idle (HG/SS: 12 s) it loops on its own.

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

These are the remaining changes from the hardware-tested reference:

- **HG/SS keep only the legendary's own materials** and prune the joints that
  only the rest of the model used.
- **Ho-Oh is sized by its animated poses.** Its animation scales it about 30×
  down from the bind pose. Joints the animation holds still keep their first
  animated pose. It has 17 materials (36 draw parts) where Giratina has 5.
- **Lugia gets baked shading.** Its textures are near-white; on the DS its
  form comes from lighting, and the tested materials are unlit. Each material
  is split into 2 bands by face normal against a light from straight above.
  Each band's material colour is the DS response
  `emission + ambient + diffuse·(0.45 + 0.75·n·l)`. Each band edge splits
  vertices, so 2 bands (1,981 vertices) keep it under the ~2,000-vertex
  budget; 4 bands made 2,564. Ho-Oh is left unlit: its textures carry its
  colour.
- **HG/SS idles are 12 s** (Giratina's is 4 s), keyed every 12 (Ho-Oh) or 6
  (Lugia) frames to stay under the largest banner proven on hardware.
- **The pictures come from the ROM** (the reference uses its own art).

## Limits

- **Size.** CGFX is at most 0x80000 bytes; materials cost about 2.7 KB each.
  The largest banner proven on hardware was about 431 KB.

  | Game | CGFX size | Key step | Vertices |
  |---|---|---|---|
  | HeartGold | 414 KB | 12 | 1,362 |
  | SoulSilver | 380 KB | 6 | 1,981 |
  | Platinum | 349 KB (as tested) | 4 | 1,680 |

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
