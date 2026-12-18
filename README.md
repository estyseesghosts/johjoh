# johjoh

![johjoh](johjoh.webp)

Johjoh is a small Aqua-Light appliance that installs your own verified
Pokémon HeartGold, SoulSilver or Platinum ROM for
[Kohjoh and Sinjoh](https://github.com/estyseesghosts). It is deliberately
one workflow: add one to three verified ROMs, choose an SD destination, press
**Install**. There are no packaging modes, no appearance choices, no
preferences window and no bundled runtime.

Johjoh has one Rust core shared by a GUI (`johjoh-gui`) and a CLI (`johjoh`).
Both call `johjoh-core`; the GUI never shells out to the CLI.

## What Install does

For every loaded, verified game, Johjoh writes a **complete** SD-root tree:

```text
3ds/
  kohjoh-gold.3dsx   kohjoh-silver.3dsx   sinjoh-platinum.3dsx
  kohjoh/data/heartgold.pak   soulsilver.pak   (+ manifests)
  sinjoh/data/platinum.pak                     (+ manifest)
cias/
  kohjoh-gold.cia   kohjoh-silver.cia   sinjoh-platinum.cia
johjoh-build.json
```

- **Game data:** the `.pak` the ports read, built from your ROM.
- **Runtime:** the matching `.3dsx`, **downloaded afresh from the current
  stable GitHub release on every install**. There is no bundled copy and no
  local override on the normal path.
- **Forwarder CIA:** a HOME Menu shortcut with authentic ROM-derived art: the
  icon and localized titles from the ROM banner, and an animated 3D scene
  composed from the title screen (Ho-Oh, Lugia or Giratina, `docs/19`).

The CIA is only a shortcut: you need a 3DS running Luma3DS and a CIA installer
such as FBI. Johjoh never copies your `.nds` into the output. Supported ROMs:
HeartGold (USA), SoulSilver (USA) and Platinum (USA, Rev 0 and Rev 1).
Unsupported or damaged ROMs are rejected before anything is written.

## GUI

Run `johjoh-gui`. It is one fixed window (about 840×600) built on GPUI and
Silvestris in **Aqua Light only**, with a two-item pictorial toolbar
(**Install**, **Log**) and a device deck: cartridges on the left, an SD card
on the right, a recessed status readout below, and one Install action. During
an install the same surface becomes progress plus Cancel. See
`docs/20-appliance-ui.md` for the normative contract and
`docs/10-gpui-silvestris-gui.md` for the implementation map.

Rom files may be added by dropping them onto the cartridge area or through
the **Choose Game ROMs** panel; both use the same verification path. The SD
card illustration itself is the destination affordance. Successful installs
leave the ROMs and destination loaded so the result stays intelligible; a
recoverable failure does too, so retrying is one click.

## CLI

The CLI is for scripting and diagnostics. `build` has no mode flags: it always
installs the complete package with a fresh runtime download.

```sh
johjoh inspect heartgold.nds                 # identify a ROM (read-only)
johjoh plan platinum.nds --out sd            # show the complete install plan
johjoh build heartgold.nds --out sd          # data + fresh .3dsx + forwarder CIA
johjoh build heartgold.nds soulsilver.nds platinum.nds --out sd
johjoh build platinum.nds --sd-root E:\      # straight onto a mounted SD card
johjoh verify sd                             # re-check a package (read-only)
johjoh bundle                                # list and verify bundled tools
johjoh render-title heartgold.nds --out art  # developer diagnostics (private!)
johjoh render-banner platinum.nds --out art
```

`--dry-run` writes nothing and runs no tools. `--overwrite-generated` replaces
only files Johjoh made earlier, never saves or unrelated files. `--json` gives
machine-readable output and `--quiet` prints only warnings and final paths.
`--title-image PNG` is a developer diagnostic, not a GUI option. Release
failures exit with code 12.

Read-only release diagnostics:

```sh
johjoh release latest                         # show current stable releases
johjoh release fetch --game platinum          # diagnostic/cache management only
```

`release fetch` maintains the per-user cache (`JOHJOH_CACHE` overrides the
location). **`build` never consumes that cache**: it resolves the current
release and downloads the asset every time. See
`docs/17-port-release-downloads.md`.

## Install / building from source

Windows x86_64 is the validated platform; Linux packages with `tools/package-appimage.sh`.
Johjoh needs no devkitPro, Python or separately installed makerom/bannertool:
the tools and forwarder templates are bundled and hash-verified. An internet
connection is required for installs (fresh runtime download).

Needs Rust 1.98 (`rust-toolchain.toml`). On Windows the GUI needs MinGW-w64
gcc/windres ahead of devkitPro's msys2 on `PATH`; `tools/dev-env.ps1` sets
that up.

```powershell
. tools/dev-env.ps1
cargo test                          # headless crates only
cargo build --release -p johjoh-cli
cargo build --release -p johjoh-gui # GUI is opt-in
pwsh tools/stage-bundle.ps1         # stage tools + forwarder templates only
pwsh tools/package-windows.ps1      # self-contained exes + zip in dist/
```

Plain `cargo build`/`cargo test` skip the GUI. `.pak` output is checked
byte-for-byte against the original Python builders, kept as test oracles.

## Status

- Aqua Light only; no dark mode, Geist, preferences, updater or simulator.
- Original art renders the game's own title scene from your ROM; see
  `docs/18-title-scene-evidence.md` and `docs/19-3d-banners.md`.
- 3D banners have not been tried on every game on hardware yet; HOME Menu
  caches banners, so delete an old forwarder before reinstalling.
- See `docs/12-validation-test-matrix.md` for the validation matrix.

## Docs

`docs/01`–`20`: architecture, ROM validation and PAK format, icons and SMDH,
title composition, CIA building, CLI contract, GUI, licensing, test matrix,
roadmap and the appliance contract.

## Licence

GPL-3.0-or-later. Third-party components and their licences are listed in
`THIRD_PARTY.md`. No commercial icon, screenshot, ROM data or bundled runtime
`.3dsx` is shipped: original art is built locally from your own ROM. Do not
distribute personalized outputs.
