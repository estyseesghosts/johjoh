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
the dedicated visual pass, but may **not** redesign the composition. This is
the locked composition for the visual refinement pass described in
`docs/21-applicance-ui-refine.txt`; the product contract above still wins on
behaviour.

- Fixed Aqua-Light utility window, approximately **820 × 560** logical px,
  fixed-size, Light only. Silvestris owns the Aqua title bar and window chrome.
- Labelled pictorial toolbar (`IconAndLabel`, non-customizable) with exactly
  two items: Install and Log. Install is selected at startup. Pictograms are
  small full-colour skeuomorphic derivatives, redrawn for their 32 × 32 slot.
- **18 px** outer body inset on every side. The whole body below the toolbar
  is **one brushed-metal appliance surface**: a deterministic soft grey
  gradient, near-horizontal low-contrast streaks, a 1 px upper highlight and
  lower seam. It is never a white document area, and Silvestris themes are
  not modified to produce it.
- Visual hierarchy, top to bottom: pictorial toolbar → cartridge rack and SD
  card on one device deck → display-scaling control → compact status/action
  strip. No permanent Build Log pane, no giant bordered group boxes, no
  two-column dashboard, no cards inside cards, no extra sidebar or wizard.
- The device deck owns most of the body: deck ≈ **285–310 px** tall; cartridge
  rack ≈ **470 px** wide; transfer channel ≈ **50–60 px**; SD region ≈
  **150–165 px** wide. Each loaded cartridge shares one fixed footprint ≈
  **140–150 px square** including caption/shadow, regardless of how many games
  are loaded. The SD card's visible body is ≈ **150–165 px** and never shifts
  between states.
- The **display-scaling row** is ≈ **50–55 px** tall, directly beneath the
  deck: one equal-width three-segment control (`1×`, `1.25×`, `2×`, default
  `1.25×`) plus a single short availability line. No per-cartridge controls.
- Beneath that, one recessed graphite **status/action strip** ≈ **56–64 px**
  tall: round lamp, one primary line, optional one-line secondary text,
  progress when needed, and the single Install / Cancel action bound tightly
  at the far right. `Open Folder` may appear immediately left of Install after
  success. There is no separate footer status bar and no oversized result
  panel.
- Canonical artwork is the authored SVG source: a dark NDS cartridge with an
  injected authentic ROM icon in its `game-artwork` clip, and the blue SD card
  with the destination name on its inset label. Those SVGs are embedded in the
  binary and are the only source of those shapes. The recessed channel between
  rack and SD is one small groove with an arrowhead: neutral / blue / active /
  green, never three parallel connectors.
- HIG-09 spacing baseline: 8 px between closely related controls, ~12 px
  around separators/groups, ~18 px window margins; then optically tune the
  bespoke deck. Blue/green is reserved for selection/readiness/success. No
  high-contrast repeating stripes, no rounded-card parody, no giant
  whitespace, no emoji or SF Symbols, no fake metal title bar, no animated
  grain.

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
capture and compare these states against the iSync/equalizer and MacTheRipper
references: empty; HG checking; HG ready; HG+SS ready; HG+SS+PT ready;
Platinum-only with disabled scaling; mixed Platinum/Kohjoh with its one-line
warning; destination absent/present; 1×/1.25×/2× selected; installing and
downloading; success; failure; Log; inactive window; and a long destination
name. Check 100%, 125%, 150% and 200% display scaling on Windows.

The gate is: no unexplained whitespace over ~18 px, no large plain-white
surface, no large featureless grey panel, fixed status baseline, three
cartridges that never resize or overlap, visibly different and pixel-sharp
HG/SS/PT icons, an SD card that never shifts, stationary low-contrast metal
grain, matched pictogram weight, no rounded web card, crisp nearest-neighbour
icon blocks, a scaling explanation that never wraps awkwardly, and blue/green
reserved for selection/readiness/success.

Headless tests cover dispatch, the stable game order, the three-candidate cap,
compositor cache invalidation, the scale mapping/availability, hook survival in
both SVGs, the fixed 60 px status baseline at four display scale factors, and
the absence of a second log pane. They cannot prove native panels, Explorer
drops, the inactive-window toolbar, or actual rasterisation quality; those stay
manual checks.
