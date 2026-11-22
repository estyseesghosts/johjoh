# Third-party components in johjoh releases

johjoh is licensed under GPL-3.0-or-later. The self-contained executables
and the AppImage carry the components below. Their licence texts are in the
`licenses/` folder of the release (in the AppImage,
`usr/share/doc/johjoh/licenses/`): `GPL-3.0.txt`, `LGPL-3.0.txt`,
`LGPL-2.1.txt`, `GCC-RUNTIME-LIBRARY-EXCEPTION.txt`, `Apache-2.0.txt`,
`makerom-LICENSE.txt`, `bannertool-LICENSE.txt` and the `font-*` OFL texts.

## Compiled into the executables (bundle)

| Component | Version / commit | Licence | Platforms |
| --- | --- | --- | --- |
| makerom ([3DSGuy/Project_CTR](https://github.com/3DSGuy/Project_CTR)) | v0.18.4, `c0488dcb6c3048e6a519716f2b21e2c65859ca75` | MIT | all |
| bannertool ([diasurgical/bannertool](https://github.com/diasurgical/bannertool)) | 1.2.0, `16d8c5a0ce02a5e06e64ab42275132fca57c04a2` | MIT | all |
| kohjoh forwarders and `kohjoh-gold.3dsx` / `kohjoh-silver.3dsx` | kohjoh v0.0.5 | GPL-3.0 | all |
| sinjoh forwarder and `sinjoh-platinum.3dsx` | sinjoh v0.0.2 | GPL-3.0 | all |
| MSYS2 runtime `msys-2.0.dll` | msys2-runtime 3.6.12-1 | LGPL-3.0-or-later (Cygwin-derived) | Windows |
| `msys-gcc_s-seh-1.dll`, `msys-stdc++-6.dll` | MSYS2 gcc-libs 16.2.0-1 | GPL-3.0 with the GCC Runtime Library Exception | Windows |
| `msys-iconv-2.dll` | MSYS2 libiconv 1.19-1 | LGPL-2.1-or-later | Windows |

The Windows makerom and bannertool are MSYS2 programs, so they need the
MSYS2 DLLs above, unmodified. Sources for those exact package versions:
<https://repo.msys2.org/msys/sources/> and
<https://github.com/msys2/msys2-runtime>.

The Linux makerom and bannertool are built from the same commits by
`tools/stage-tools-linux.sh`, with the C++ runtime linked statically
(libstdc++ / libgcc, GCC Runtime Library Exception).

## Ported into johjoh's own code

| Component | Licence | Where |
| --- | --- | --- |
| [skyfloogle/pycgfx](https://github.com/skyfloogle/pycgfx) (`1f78850`): the CGFX object layout and serializer | MIT, Copyright (c) 2025 Floogle (`licenses/pycgfx-LICENSE.txt`; the licence was added in `6c2e0cd`, after the ported commit) | `crates/johjoh-art/src/cgfx` |
| pokeplatinum-3ds `tools/banner3d` (Sinjoh): NSBMD/NSBCA to banner scene | GPL-3.0 | `crates/johjoh-art/src/banner3d` |
| [apicula](https://github.com/scurest/apicula): NitroSystem format knowledge only, via the above (no code) | n/a | `crates/johjoh-art/src/banner3d/nitro.rs` |

## Compiled into the desktop app

| Component | Licence |
| --- | --- |
| [GPUI](https://github.com/zed-industries/zed) (Zed, rev `6b720973027999bae402df23d469026f4cced988`) | Apache-2.0 |
| [Silvestris](https://github.com/estyseesghosts/silvestris) (`source-list-shell`, `d1db8f0c`) | **not yet declared**: Silvestris has no licence file |
| Lato 2.015, Inter, Geist Mono, Source Code Pro (embedded by Silvestris) | SIL Open Font License 1.1 |

The Rust crates in both executables are under their own permissive
licences. Generating that list (for example with `cargo about`) is still to
do before a public release.

## Not included

No Nintendo or Game Freak data is included. ROMs, PAKs, composed title art,
and personalized CIA, SMDH and banner files are created on the user's
machine from the user's own ROM, and are never distributed.
