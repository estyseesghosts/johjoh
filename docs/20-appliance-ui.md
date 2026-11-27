# Johjoh appliance contract (normative)

This document is the binding product and presentation contract for this pass.
It freezes the product *before* layout work begins so obsolete state in the old
GUI cannot survive behind a new face. When another document disagrees with
this one, this one wins for the current pass. See `docs/johjoh-update.txt` for
the change request and `docs/02-architecture-and-rust-api.md` for the Rust API
level that this document overrides where they conflict.

## 1. Product contract

Johjoh is a small Aqua-Light appliance that does exactly one job:

1. Accept **one to three** supported `.nds` ROMs.
2. **Verify** each ROM with the existing hash allowlist (`inspect::verify`).
3. Create **authentic ROM-derived HOME Menu art** from each verified banner
   and title scene — never programmer art, never a synthesized cover.
4. **Download the current stable** Kohjoh/Sinjoh `.3dsx` fresh from GitHub on
   *every* install (exact asset name; verified; no bundled fallback).
5. Install a **complete package tree** to a destination the user chose:
   `.pak`, manifest, freshly downloaded `.3dsx`, forwarder CIA, and
   `johjoh-build.json`.

There is exactly one main action, **Install**, and one default page,
**Install**. Every loaded, verified game is installed in **one operation**.
There are no packaging modes, no appearance modes, no bundled/latest choice,
no updater, no preferences window, no Simple/Expert switch, no removable-volume
browser, no simulator and no cover-art downloader.

A recoverable failure must leave the **destination and the verified ROMs
selected** so the user can retry. Only a file-panel interaction may change
inputs; inputs never change while a job is active.

## 2. User-visible operating states

The only states are `empty`, `checking`, `ready`, `installing`, `success`, and
`failure`. `Log` is a *view of activity*, not a workflow and not a seventh
state. Transitions:

```
empty --add ROM--> checking --verified--> ready
checking --bad ROM--> failure (ROM row only)
ready --choose Install--> installing
installing --done--> success
installing --cancel/failure--> failure
failure/success --panel input--> ready (or empty)
```

State rules:

- `empty`: dim cartridge silhouette, `Drop ROM` label, dim SD card, status
  lamp neutral, Install disabled.
- `checking`: neutral cartridge(s), empty label, amber status, Install disabled.
- `ready`: real ROM icons on verified cartridges, destination chosen, green
  readiness lamp, connector blue, Install enabled.
- `installing`: deck stays recognizable but visually subdued; status display
  and progress dominate; Install is replaced by Cancel.
- `success`: green lamp and connector, `Installed N games.`, cartridges and
  destination stay loaded; the app stays/returns on Install.
- `failure`: red lamp, one short recovery sentence on the primary line, full
  detail in Log; cartridges and destination stay loaded.

## 3. Visual contract (numbers)

The implementer may optically adjust the numbers below by a few pixels during
the dedicated visual pass, but may **not** redesign the composition.

- Fixed Aqua-Light utility window, approximately **840 × 600** logical px.
- Labelled pictorial toolbar (`IconAndLabel`, non-customizable) with exactly
  two items: Install and Log. Install is selected at startup.
- **18 px** outer body inset on every side.
- **12 px** major vertical gaps between body bands.
- The device deck owns most of the body: deck ≈ **330 px** tall; cartridge
  region ≈ **500 px** wide on the left; SD region ≈ **220 px** on the right;
  ≈ **40 px** between them for a quiet connector.
- Beneath the deck, a recessed graphite status display **72–80 px** tall.
- The Install control sits in the lower-right; Cancel replaces it during a
  job. No other body control competes with it.
- Cartridges are identical, fixed-size objects (visible body ≈ **126 × 112**,
  label ≈ **76 × 76**, ROM icon NN-scaled 32 → **64 × 64** exactly). The SD
  card is ≈ **170 × 135** and never shifts between states. All artwork is
  drawn at its intended slot size (toolbar 32 × 32) with one overhead light
  source, straight-on shelf perspective, and consistent material weight.

HIG-09 spacing baseline: 8 px between closely related controls, ~12 px around
separators/groups, ~20 px window margins; then optically tune the bespoke
deck. Blue/green is reserved for selection/readiness/success. No fake brushed
metal, no rounded-card parody, no giant whitespace, no emoji or SF Symbols.

## 4. Source-level definition of done

The final source must contain **none** of the following:

- `ArtMode::Programmer` or any programmer-art function/test.
- GUI `PackageKind`, `Layout`, `latest_release`, `generic_games`, or a
  developer-only title-image control.
- Bundled app fallback (`AppOrigin::Bundled`/`Local`, `ReleasePolicy::Bundled`,
  per-game `.3dsx` overrides) on the normal build path.
- Generic-art bundle files or manifest entries.
- GPUI path prompts in the GUI; both file choices use Silvestris panels.
- A permanent log quadrant; Log is a real secondary page.

All normal builds are complete SD-root packages with a fresh online runtime
fetch. Read-only diagnostics (`inspect`, `verify`, `render-title`,
`render-banner`, `release latest`, `release fetch`) are allowed and do not
complicate the appliance.

## 5. Visual verification gate

The visual pass is separate from implementation. On a desktop with a display,
capture and compare these eight states against the iSync/equalizer and
MacTheRipper references: empty, one-ROM-checking, one-ROM-ready, three-ROM-
ready, installing, success, failure, and Log. Check 100%, 125%, 150% and 200%
scale, the inactive-window toolbar state, and a long destination name.

The gate is: no unexplained whitespace over ~18 px, no large featureless grey
panel, fixed status baseline, identical cartridge dimensions, an SD card that
never shifts, crisp nearest-neighbour icon blocks, and blue/green reserved for
selection/readiness/success. Headless scenario tests cover dispatch and layout
but cannot prove native dialogs, Explorer drops or rasterisation; those remain
manual checks.
