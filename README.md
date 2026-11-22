# johjoh

Package your own Pokémon HeartGold, SoulSilver or Platinum ROM for
[Kohjoh and Sinjoh](https://github.com/estyseesghosts): game data, the `.3dsx`
program and a HOME Menu forwarder CIA, ready to copy to a 3DS SD card.

johjoh is a single Rust core with a GUI (`johjoh-gui`) and a CLI (`johjoh`).
Both run the same validation and packaging code. It works offline and needs no
devkitPro, Python, makerom or bannertool install: the tools, forwarders and
`.3dsx` files are bundled in the executables.

## What it builds

For each game you choose, johjoh writes an SD-card tree:

```text
3ds/
  kohjoh-gold.3dsx   kohjoh-silver.3dsx   sinjoh-platinum.3dsx
  kohjoh/data/heartgold.pak   soulsilver.pak   (+ manifests)
  sinjoh/data/platinum.pak                     (+ manifest)
cias/
  kohjoh-gold.cia   kohjoh-silver.cia   sinjoh-platinum.cia
johjoh-build.json
```

- **Game data:** the `.pak` Kohjoh/Sinjoh read, built from your ROM.
- **Programs:** the matching `.3dsx` files.
- **Forwarder CIA:** a HOME Menu shortcut that launches the `.3dsx` through
  Luma3DS. With `--art original` its icon and localized title come from your
  ROM, and its banner is an animated 3D scene: the title screen's Ho-Oh, Lugia
  or Giratina, with its own model and idle animation, in front of the game's
  logo (`docs/19`). With `--art programmer` it uses
  Kohjoh/Sinjoh's own art, and needs no ROM at all.

The CIA only installs a shortcut. You need a 3DS running Luma3DS with
homebrew support, and a way to install CIAs, such as FBI. johjoh never copies
your `.nds` into the output.

Supported ROMs: HeartGold (USA), SoulSilver (USA), Platinum (USA, Rev 0 and
Rev 1). Unsupported or malformed ROMs are rejected before anything is written.

## Install

Windows x86_64 only for now. Download `johjoh-<version>-windows-x86_64.zip`,
unzip it, and run `johjoh-gui.exe` or `johjoh.exe`. Each executable unpacks
its bundle on first use to `%LOCALAPPDATA%\johjoh\` and checks it against a
built-in hash manifest.

## GUI

Run `johjoh-gui.exe`. It is a single sparse window built on GPUI and the
Silvestris library, in the Aqua Light appearance. Pick your ROM(s), choose
what to build and where, and go. It has a checkbox to download the latest
Kohjoh/Sinjoh release instead of using the bundled `.3dsx`.

## CLI

```sh
johjoh inspect heartgold.nds                 # identify a ROM (read-only)
johjoh plan platinum.nds --out sd            # show what build would write
johjoh build heartgold.nds --out sd          # data + .3dsx + CIA, original art
johjoh build heartgold.nds soulsilver.nds platinum.nds --out sd
johjoh build platinum.nds --kind data --out sd
johjoh build platinum.nds --sd-root E:\      # straight onto a mounted SD card
johjoh forwarder --game soulsilver --art programmer --out cias   # no ROM needed
johjoh forwarder --rom soulsilver.nds --out cias
johjoh verify sd                             # re-check a package (read-only)
johjoh bundle                                # list and verify bundled tools
```

`--kind` is `full` (default), `data` or `cia`. `--art` is `original`
(default, needs your ROM) or `programmer`. `--dry-run` writes nothing and runs
no tools. `--overwrite-generated` replaces only files johjoh made earlier; it
never touches saves or other files. `--json` gives machine-readable output
and `--quiet` prints only warnings and final paths. `johjoh <command> --help`
lists every option.

### Port releases

By default johjoh stages the `.3dsx` it ships with. To use the newest stable
Kohjoh/Sinjoh release instead:

```sh
johjoh build heartgold.nds --out sd --port-release latest
johjoh release latest                         # show what the latest releases are
johjoh release fetch --game platinum          # download and cache one
```

Downloads are checked against the release's published digest, cached per user
(`JOHJOH_CACHE` overrides the location) and reused afterwards. `--offline`
uses the cache only, `--refresh-releases` re-checks, and
`--app-3dsx GAME=PATH` stages a file of your own and wins over everything.
Release failures exit with code 12. Details: `docs/17-port-release-downloads.md`.

## Building from source

Needs Rust 1.98 (`rust-toolchain.toml`). On Windows the GUI also needs a
MinGW-w64 gcc/windres ahead of devkitPro's msys2 on `PATH`; `tools/dev-env.ps1`
sets that up.

```powershell
. tools/dev-env.ps1
cargo test                          # headless crates only
cargo build --release -p johjoh-cli
cargo build --release -p johjoh-gui # GUI is opt-in
pwsh tools/stage-bundle.ps1         # stage makerom/bannertool and port files
pwsh tools/package-windows.ps1      # self-contained exes + zip in dist/
```

Plain `cargo build` and `cargo test` skip the GUI. The `.pak` output is
checked byte-for-byte against the original Python builders, kept as test
oracles.

## Status

- Windows is the validated platform. The code has seams for other platforms,
  but macOS is not planned. A Linux AppImage script exists
  (`tools/package-appimage.sh`) and is not part of this release.
- Original art renders the game's own title scene from your ROM: the logo
  plus Ho-Oh, Lugia or Giratina, drawn by johjoh's CPU renderer
  (`johjoh render-title ROM --out DIR` shows every layer). It has not yet been
  compared against reference captures; see `docs/18`.
- The 3D banners have not been tried on hardware yet. Only the Platinum
  layout they build on has been (`docs/19`). The HOME Menu caches banners, so
  delete an old forwarder before installing a new one. `johjoh render-banner
  ROM --out DIR` writes the CGFX and a preview sheet.
- Not yet hardware-verified for every game from the HOME Menu; see
  `docs/12-validation-test-matrix.md`.

## Docs

Design notes live in `docs/` (`01`–`19`): architecture, ROM validation and
PAK format, icons and SMDH, title-screen composition, CIA building, CLI
contract, GUI, licensing, test matrix and roadmap.

## Licence

GPL-3.0-or-later. Third-party components and their licences are listed in
`THIRD_PARTY.md`. No commercial icon, screenshot or ROM data is shipped:
original art is built locally from your own ROM. Do not distribute
personalized outputs.
