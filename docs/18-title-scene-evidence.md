# Title scenes: implementation and SceneEvidence

This is the record for the title-scene renderer: what it does, where each recipe
value comes from, and what has not been verified. The design is in `docs/05`–`07`.

## What is implemented

- `crates/johjoh-art/src/nitro/`: bounded decoders.
  - `g2d.rs` handles NCLR, NCGR and NSCR.
  - `tex.rs` handles TEX0, all seven texture formats.
  - `model.rs` handles NSBMD: nodes with pivot rotations, materials, shapes, envelopes and SBC.
  - `anim.rs` handles NSBCA (joints), NSBTA (texture SRT), NSBTP (pattern) and NSBMA (material colour).
- `g3d.rs`: a CPU model of the DS geometry and rendering engines.
  - Geometry: the matrix stack, lighting, vertex and texture-coordinate transforms, and primitive strips.
  - Rendering: near clipping, culling, the W-buffer, modulate and decal, the translucent sort, and alpha blending.
- `draw.rs`: the NitroSystem draw path.
  - Includes the SBC interpreter, NODEMIX envelopes, basic and Maya scaling, the global material defaults and colour masks, and Maya texture matrices.
  - Written from the decompiled NitroSystem (`g3d_sbc.c`, `g3d_cgtool_*.c`, `g3d_anm*.c`) in pokeheartgold.
- `bg.rs`: DS BG mode 0. It covers 4bpp and 8bpp tiles, flips, standard and extended palettes, scrolling, priorities, the 3D layer on BG0, and BLDCNT alpha and brightness.
- `compose.rs`: runs a recipe and produces:
  - both screens
  - the 3D layer
  - every BG layer
  - a mask of the legendary only
  - the 256×128 banner, with its check
- `recipes/*.title_scene.recipe.json`: one per game. Each recipe holds only numbers and title-archive member indices.
- `johjoh render-title ROM --out DIR`: writes all of the above as PNGs, then prints the banner check.

Nothing falls back. A missing member, an unsupported feature or a failed banner check is an error. Every
decoder and the compositor run in CI on synthetic fixtures only. No ROM-derived image is committed.

## The banner is a documented recomposition

On both families the logo is on the upper screen and the legendary is on the lower screen. HGSS swaps the screens so that the 3D engine drives the lower screen.
No single DS frame holds both, so the banner is assembled like this:

1. The upper screen's back layers are composed first, with their own blend settings.
2. The lower screen's 3D layer goes on top of those, cropped at `banner.src3d` and placed at `banner.dst3d`.
3. The logo BG goes in front.
4. The result is cropped from the upper screen at `banner.top_y`.

The crops were chosen by search: keep at least 97% of the logo, then show as much of the legendary as possible.

The banner check (`BannerCheck`) is computed on every render:

- At least 97% of the logo layer must be inside the banner.
- At least 30% of the legendary must be visible, meaning inside the crop and not under the logo. The legendary mask is the set of polygons whose material enables a light. The sky, clouds and sparkles are unlit, so they are excluded.

Results on the developer's ROMs:

| Game | Logo kept | Legendary visible |
|---|---|---|
| HeartGold | 100% | 37.6% (Ho-Oh) |
| SoulSilver | 100% | 55.0% (Lugia) |
| Platinum Rev 1 | 100% | 32.1% (Giratina) |

## SceneEvidence — HeartGold / SoulSilver

The source is pokeheartgold `src/title_screen.c` at commit a541ad23. The archive is `a/0/4/6`, with 44 members, none of them compressed.

| Recipe value | Evidence |
|---|---|
| Upper screen = sub engine | `GfGfx_SwapDisplay()` in the setup |
| Upper BG1 footer: chars 15, screen 17, 4bpp, priority 0 | `TitleScreenAnim_Load2dBgGfx`, `TitleScreen_InitBgs` |
| Upper BG2 logo: chars 3 (HG) / 1 (SS), screen 0, 8bpp, priority 0 | same functions |
| Upper BG3 halo: 34/35 (HG), 36/37 (SS), 8bpp, priority 3 | same functions |
| Sub palette: member 4 (HG) / 2 (SS); main palette 13 / 14 | `GfGfxLoader_GXLoadPal` |
| No extended palettes | VRAM banks: `GX_VRAM_SUB_BGEXTPLTT_NONE` |
| Logo vofs 15, alpha 31/0 on BG0, BG3, OBJ and backdrop | `TitleScreenAnim_FadeInGameTitleLayer` (timer capped at 31, offset timer/2) |
| Glow: rows 8–15 toward RGB(12,12,12) over 160; IN to 61, OUT, 21-frame pause | `TitleScreenAnim_RunTopScreenGlow` (applies to both HG and SS) |
| Models: Ho-Oh 25 + 26/27/29/28, sparkles 38/39/40; Lugia 20 + 21/22/23/24, sparkles 41/42/43 | `TitleScreen_Load3DObjects` calls |
| Translation (30, 95, 0), scale 1 | anim object setup |
| Camera target (−2, 124, −38); eye (625, 152, 256) for HG, (420, 87, 331) for SS | `TitleScreenAnim_SetCameraInitialPos`, `cameraPosEnd` applied in `TITLESCREEN_ANIM_SETUP` |
| FOV index 0xB60, aspect 4:3, near 0 | `Camera_Init_FromTargetAndPos`, `Camera_SetPerspectiveClippingPlane` |
| light0 is normalized (0, 1, 0). Packed into 10 bits it wraps to −1 (fx16 4096). light1 is (0, 0.476807, 0). Both are white. | `TitleScreenAnim_SetCameraInitialPos`, `NNS_G3dGlbLightVector` |
| Lower BG0 = 3D at priority 1; backdrop black | `G2_SetBG0Priority(1)`, `BG_SetMaskColor` |
| Frame 100: the anim frame is 99, the glow step comes from the state machine, and the camera has not started its script | `TitleScreenAnimObjs_Run`, camera timer |

These elements are left out on purpose. They are not part of the static art:

- the blinking "Touch to start" text (bottom screen, a font window)
- the camera script that starts after the still

## SceneEvidence — Platinum

The source is pokeplatinum `src/applications/title_screen.c` at commit 62bdaacd. The archive is `demo/title/titledemo.narc`, with 29 members, none of them compressed.

| Recipe value | Evidence |
|---|---|
| Upper BG1: chars 23, screen 25, 4bpp, priority 1 | `TitleScreen_LoadTopScreenBg` (steady state) |
| Upper BG2 logo: chars 12, screen 22, 8bpp, 512×256, extended palette slot 2 = member 11, priority 0 | `TitleScreen_Load2DGfx` (`PAL_LOAD_SUB_BGEXT`, offset 0x4000) |
| Upper BG3: chars 23, screen 24, 4bpp, priority 3; sub palette 7 | `TitleScreen_Load2DGfx`, BG templates |
| Upper blend: alpha BG1 over BG3, 10/10 | `G2S_SetBlendAlpha(BG1, BG3, 10, 10)` |
| Lower BG1 "GAME FREAK" footer: chars 5, screen 3; palette 4 rows 1–3 | `gf_presents` loads, `PLTT_OFFSET(1)`, 3 rows |
| Lower BG3: chars 26, screen 27, priority 3; main palette 6 | border loads |
| Giratina: model 1, NSBCA 2, NSBTA 0 | `TitleScreen_Load3DGfx` |
| Camera target (0, 100, −18), eye (−64, 192, 484), FOV 15.996°, clip 0..300 | `TitleScreen_InitCoordinates`, `Camera_InitWithTargetAndPosition`; `MAIN_STATE_CONFIGURE_BGS` sets the end position |
| light0 = normalize(target − eye); light1 = (−0.5534, 0.4768, −0.6828); both white | `TitleScreen_InitCoordinates`, `NNS_G3dGlbLightColor(LIGHT1, white)` |
| Hover: angle += 2 each frame, y −= sin(index-as-degrees) × 0.3, reproducing the game's bug | the per-frame render function, lines 645–653 |

This element is left out on purpose: the blinking "Press Start" text, on sub BG0.

Giratina's gold materials (`lambert2` and `lambert3`) are fully emissive: emission is 0x7FFF and only light0 is enabled. The bright gold is therefore what the data asks for. It is not a lighting bug.

## Not verified

- **Reference captures.** No emulator or hardware capture was compared pixel by pixel. The images were inspected by eye against the games as remembered. Both of these are assumptions that a capture would settle:
  - the face-winding convention
  - the texture-matrix convention
- **Platinum Rev 0.** Only a Rev 1 ROM was available. The title code and archive are expected to match, but this has not been checked.
- **HOME Menu.** No banner was viewed on an Old 3DS or New 3DS.
- **Hover from a skipped intro.** The hover accumulates from the first title frame. If the player skips the intro, Giratina's height may differ by a few units.
- **Unused hardware features.** Toon and highlight shading, ENVMAP and PRJMAP, and texture-matrix modes other than Maya are not implemented. They error out rather than approximate. None of the three scenes uses them.
