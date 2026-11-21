# CLI contract and complete SD-card output workflows

## Binary and subcommands

Single cross-platform executable `gamepack`; GUI launch by default when invoked without CLI arguments in desktop distribution, but `--help`, `--version` and subcommands work without a display server. On headless systems no implicit GUI startup. All operations support `--json` for machine-readable result/event output with schema version.

```sh
# read-only: identify game, revision and NDS title metadata
gamepack inspect path/to/heartgold.nds

# read-only: show exactly what will be built and what paths will be touched
gamepack plan heartgold.nds --art original --kind full --out ./sd

# normal end-user flow, complete SD tree + personalized forwarder
gamepack build heartgold.nds --art original --kind full --out ./sd

# game from ROM, with project's existing icon/banner
gamepack build platinum.nds --art programmer --kind full --out ./sd

# no ROM: generic forwarder CIA only
gamepack forwarder --game soulsilver --art programmer --out ./cias

# ROM present: personalized forwarder only (requires game files separately)
gamepack forwarder --rom soulsilver.nds --art original --out ./cias

# data-only preparation
gamepack build platinum.nds --kind data --out ./sd

# multiple supported ROMs into a common SD tree
gamepack build heartgold.nds soulsilver.nds platinum.nds --kind full --art original --out ./sd

# direct mounted SD copy, preserving unrelated content and saves
gamepack build platinum.nds --kind full --sd-root E:\\

# verify a previously generated package, no writes
gamepack verify ./sd

# diagnostics, local copyrighted intermediate assets, opt-in only
gamepack render-title heartgold.nds --out ./private-debug/ --audit
```

Possible `--kind` values: `full | data | cia`; no `self-contained` or `native-cia` option exists. `--art original` requires a verified local ROM. `--art programmer` can be ROM-free only for `forwarder --game` / `--kind cia`. Explicit failures must communicate this distinction.

## CLI output policy

- Human log: game identification, ROM hash first/last 8 chars (avoid unnecessary path disclosure), source size, pack progress bytes/files, title frame recipe, CIA/tool version and output path(s).
- `--quiet` prints warnings and final paths only; `--json` prints versioned event JSON lines to stdout, errors to stderr as structured JSON.
- Exit 0 success; nonzero stable typed codes for invalid arguments, unsupported ROM, malformed ROM, missing bundle input, art failure, external tool failure, destination conflict, verification failure, cancelled, unexpected internal failure.
- Never claim `CIA ready` if only SMDH/banner generated. Final line after verification/commit only.
- `--dry-run` no writes, no child tool execution, includes estimated output sizes and conflicting destination paths.
- `--overwrite-generated` replaces recognized files only after source/ownership validation and explicit intent. Never delete `.sav` or unspecified content.
- Useful developer options: `--tool-override` only with `--unsafe-developer-tools`, `--keep-intermediates`/`--debug-art` opt-in, `--print-profile` to show hashes/version.

## SD-card target layout

```text
sd-root/
  3ds/
    kohjoh-gold.3dsx
    kohjoh-silver.3dsx
    sinjoh-platinum.3dsx
    kohjoh/
      data/
        heartgold.pak
        heartgold.manifest.json
        soulsilver.pak
        soulsilver.manifest.json
    sinjoh/
      data/
        platinum.pak
        platinum.manifest.json
  cias/
    kohjoh-gold.cia
    kohjoh-silver.cia
    sinjoh-platinum.cia
  gamepack-build.json
```

Only add files for the selected games. `gamepack-build.json` may be at package root outside the SD card if desired, but never expose source OS user paths by default. The layout mirrors current Kohjoh and Sinjoh expectations. Do not nest the two games' executable binaries in the wrong `3ds/` subfolder.

## Distinguish the two CIA modes

**`--kind cia` only**: produces just the forwarder CIA. For `--art original`, local source ROM is still required to extract original icon/title and compose the static title banner. For `--art programmer`, ROM not required. The resulting CIA by itself cannot launch the game unless SD `.3dsx` and `.pak` already exist.

**`--kind full`**: always requires ROM(s), packages game data, stages version-compatible precompiled `.3dsx`, generates chosen forwarder CIA and build manifest. It must **not** copy the `.nds` into output; it can warn users to retain their original copy separately.

**`--kind data`**: game-data `.pak` + manifest, no CIA. Optionally stage `.3dsx` behind a clearly documented flag, but do not silently change intended output kind.

## Mounted SD workflow

1. Present volume/root path and planned output tree. GUI uses system folder picker, CLI `--sd-root`.
2. Confirm SD is writable, enough space and not a bare system root. Require safe traversal/normalized path and reject symlink redirection for owned output paths.
3. Detect existing `3ds/kohjoh`, `3ds/sinjoh`, `/cias`; identify recognized generated files. **Never overwrite or delete game saves** wherever ports store them.
4. Stage each new output to `*.part-<runid>` in the destination directory, hash/reopen, then replace via atomic rename where filesystem allows. Maintain a small rollback/journal file for partially completed multi-file installation; fsync as appropriate.
5. If an existing forwarder with matching title ID already installed, the installer application cannot remove it on the 3DS. Explain that FBI reinstall/update might be needed and icons can be cached by HOME Menu.
6. Completion summary prints paths installed and the action required on console: install CIA using FBI, launch HOME Menu title; a configured Luma3DS with homebrew loader support is required.

## Name/path handling

- Do not trust user-provided ROM filenames as output names. Use edition profile to generate stable basename, never `../../` from strings.
- Exact console target paths encoded in forwarder ELF must not be user-selectable without rebuilding the ELF (out of scope).
- Avoid case-insensitive collisions on FAT32/exFAT/Windows and macOS configurations. Prefer ASCII output basenames and ensure no reserved device filenames.
- For paths with non-ASCII characters/spaces, validate bundled native tool handling per platform. If third-party tool can't handle a Unicode path, stage under short ASCII-only temp path and rename final output.

## Console runtime note

`hb:ldr` forwarding depends on Luma internals. The installed CIA cannot turn a stock 3DS into a homebrew-capable console. The packager should not download or flash console firmware, and it must not claim that staging files constitutes CIA installation.
