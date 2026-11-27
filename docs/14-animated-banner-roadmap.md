> **Historical design note.** `docs/20-appliance-ui.md` is normative for this pass. Programmer art, packaging modes, bundled runtime `.3dsx` files and theme/mode choices described below no longer exist; see `docs/09` and `docs/17` for the current CLI and release contract.

# Roadmap: animated upper-screen 3DS banners (after static v1)

> **Status (2026-11-21):** R3 and R4 are implemented. Original art builds an
> animated 3D CGFX banner from the ROM; see `docs/19-3d-banners.md`. R2 was
> covered by the Platinum banner tested on hardware in pokeplatinum-3ds.
> Static banners remain for `--title-image` and programmer art.

## Explicit distinction

- **V1 output:** title frame is **fully composed from the user's ROM**, including a *still render* of original 3D Ho-Oh/Lugia/Giratina as appropriate; final 3DS HOME Menu banner is a **static raster banner** packaged with bannertool.
- **Roadmap:** true 3DS HOME Menu banner scene using CGFX models/animation (animated Ho-Oh, Lugia or Giratina), potentially accompanied by Nintendo-owned audio extracted from user's ROM. Any music/voice would be local only and add license and size/testing complexity.
- The HOME Menu small/large SMDH icon is static; animated DSi icon sequences are not directly supported in SMDH. Possible future animated icon-like motifs must instead be represented in the upper banner, not misadvertised as animated SMDH.
- This roadmap does **not** change the forwarder model: still no self-contained CIA or ROM-in-CIA packaging.

## Technical background

The 3DS banner ExeFS data is a CBMD container carrying CGFX and CWAV structures. A custom animated CGFX may include 3D objects, materials, textures, model animations, cameras and other animation groups; verify supported HOME Menu draw/animation mechanisms and file-size budget on hardware (a custom banner is *not* a freely programmable game executable).

References: https://3dbrew.org/wiki/CBMD and https://github.com/3DSGuy/Project_CTR/tree/master/makerom . Research CGFX toolchains and banner authors independently; do not assume that a general game NSBMD→CGFX converter can represent all DS material/animation semantics. Investigate `pycgfx` or similar only as code/reference with actual license/provenance checks.

## Proposed progression

**R1 — format audit:** create or adapt an open-source CGFX/CBMD read-only inspector; inventory what `bannertool` currently generates for static 256×128, what native retail animated banners contain, max buffer/size constraints and HOME Menu behaviors. No Nintendo retail banner files distributed.

**R2 — synthetic animated banner:** authored primitive with original project-owned geometry and motion (spinning cube or noncommercial creature), validate import into makerom, animation playback on Old 3DS HOME Menu, cache/reinstall behavior and acceptable asset budget. This proves exporter before touching Nintendo models.

**R3 — DS title model conversion:** from local user ROM only, decode NSBMD, NSBTX, NSBCA and texture/other animations actually present; map skeletal joints and hierarchy, materials, texture formats, alpha/culling, frame rate and loops into 3DS CGFX object/material/animation equivalents. Where semantics differ, bake/simplify only with explicit quantified fidelity tests.

**R4 — three personalized animated scenes:** Ho-Oh and Lugia each using HGSS title resources and Giratina using Platinum title resources. Preserve the correct game logo/backdrop (could remain static art plane) behind animation; camera and composition adapted for HOME Menu's 3D presentation rather than blindly exporting DS 256×192 coordinates.

**R5 — polish:** optional ROM-derived banner audio only if feasible and user-opted, duration/loop, two-screen interaction if supported, 3D depth/stereo check, low-power/performance impact and Old 3DS stability. Animated output remains optional; static banner remains available with identical title ID.

## Risk and acceptance tests

- HOME Menu animation size/CPU/GPU complexity on Old 3DS might be much more constrained than on New 3DS. Benchmark using original 2011 hardware; avoid geometry/texture bombs.
- CGFX supports 3D but not necessarily every NSBMD shading/texture animation operation. Maintain a compatibility matrix and always permit static fallback by **user choice**.
- Resource scaling, 3D effect, alpha blend, clipping, skeletal updates and timing across HOME Menu idle/selection states require actual testing.
- Confirm changing animated vs static banner does not change title ID, forwarder ELF, `.pak` or save behavior. Validate GIF-like preview is not mistaken for real 3DS CGFX playback.
- No game model/texture/animation exported to public tests, binaries or release docs; local-only generation remains the core design.

## Explicit exclusions

No recompilation of game code, no port renderer modifications required for banner export, no retail Nintendo title ID reuse, no self-contained ROM CIA, no HBL/firmware installation, no required cloud rendering or conversion service.
