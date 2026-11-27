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

These numbers are the **starting implementation contract**, not a range to
reinterpret optically. This is the locked composition for the final visual
correction pass described in `docs/22-appliance-ui-refine.txt`; the product
contract above still wins on behaviour. Do not redesign product behaviour in
this pass.

- Fixed Aqua-Light utility window, **800 × 480 logical px**, fixed-size, Light
  only. Silvestris owns the Aqua title bar and window chrome. The same frame
  applies to Log.
- Labelled pictorial toolbar (`IconAndLabel`, non-customizable) with exactly
  two modes: **Install and Log only**. Install is selected at startup. The Install
  pictogram is the canonical `nds-cart.svg` rendered at 32 × 32; the Log
  pictogram is `docs/console.png` rendered at 32 × 32 with its aspect ratio and
  transparency intact. No hand-drawn substitutes.
- **18 px** outer body inset on every side. The whole body below the toolbar
  is **one brushed-metal appliance surface**: a deterministic soft grey
  gradient, barely visible low-contrast streaks, a 1 px upper highlight and
  lower seam. It is never a white document area, and Silvestris themes are
  not modified to produce it.
- Visual hierarchy, top to bottom: pictorial toolbar → cartridge rack →
  engraved transfer groove → SD card → compact Display control → compact
  graphite status/action strip. No permanent Build Log pane, no giant
  bordered group boxes, no two-column dashboard, no cards inside cards, no
  extra sidebar or wizard.
- The fixed composition is **vertically centered in the body**, never pinned
  to the top with unused space left underneath. Use ~10 px between the device
  row and the scale section, then ~10 px between the scale section and the
  status strip, with ≥12 px optical breathing room at the top and bottom. Any
  leftover pixels after toolbar metrics are distributed above and below the
  appliance, never added to the tray.
- The device row and the scaling region share one **680 px-wide centered
  parent**, so their left edges align. The device row is ~210 px high and
  contains exactly, in order: **460 px** rack, **14 px** gap, **42 px**
  connector, **14 px** gap, **150 px** SD device. No `flex_1()` and no
  16 px generic gap in this mechanism.
- The tray is a shallow **460 × 200 px** equipment bay: three **140 × 140 px**
  cartridges plus two 10 px gaps leave 10 px at each side. Cartridges are
  vertically centered in the tray. The tray reads as a recess in the same
  chassis (8–12% luminance difference), with no rounded corners, no title, no
  inner panel per cartridge and **no `johjoh` engraving**.
- The **display-scaling row** is ~**52 px** high, directly beneath the device
  row: `Display:` in regular system text, then a compact three-segment control
  at **62–64 px per segment** (`1×`, `1.25×`, `2×`, default `1.25×`), then a
  short description that changes with the selected scale. At most one small
  secondary line states Sinjoh's lack of scaling. No per-cartridge controls,
  no 120 px segments, no technical `field_scale` wording.
- Beneath that, one recessed graphite **status/action strip** is exactly
  **56 px** high: round lamp, one primary line aligned to a fixed baseline,
  optional one-line secondary text, the single ~110 px progress bar, and the
  one Install / Cancel action bound tightly at the far right. `Open Folder`
  may appear immediately left of Install after success. There is no separate
  footer status bar and no oversized result panel.
- Canonical artwork is the authored SVG source: a dark NDS cartridge with an
  injected authentic ROM icon in its `game-artwork` clip, and the blue SD card
  with the destination name on its inset label. Those SVGs are embedded in the
  binary and are the only source of those shapes. Dimming is applied to the
  **image element's alpha**, never a rectangular overlay behind a transparent
  asset. The recessed channel between rack and SD is one small 42 × 12-ish
  groove with a single arrowhead: neutral / blue / active / green; it is a
  static engraving, never a second progress control, animation or orange
  warning state.
- HIG-09 spacing baseline: 8 px between closely related controls, ~12 px
  around separators/groups, ~18 px window margins; then optically tune the
  bespoke device row. Blue/green is reserved for selection/readiness/success.
  No high-contrast repeating stripes, no rounded-card parody, no giant
  whitespace, no emoji or SF Symbols, no fake metal title bar, no animated
  grain.

### Locked visual rules for this pass

1. No large grey card around the rack; it is a shallow recess in the metal.
2. No permanent filesystem path below the SD card. The destination name lives
   on the authored SD label; the full path is available only in Log (or a
   tooltip), never as a second visible line.
3. No `johjoh` engraving in the tray.
4. No rectangular backgrounds behind transparent SVG assets, in any state.
5. Exactly one progress indicator: `status-progress`. The transfer groove has
   no `ProgressIndicator` and no `channel-progress` selector.
6. No inline `Add Game…` text on a cartridge label. `Add Game…` is the caption
   below the blank cartridge; drag-over changes it to `Drop ROM`.
7. Compact display selector and compact status/action strip at the exact
   heights above.
8. Install and Log are the only toolbar modes.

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
references: empty; one HG ready; HG+SS; HG+SS+PT with Add Game visible;
Platinum only; mixed Kohjoh/Sinjoh; installing; success; failure; Log; and
inactive window. Also test a long destination name and 100%, 125%, 150% and
200% display scaling on Windows.

Reject the pass if any of these remain: rectangular backgrounds around the
transparent cartridges or SD card; more than one progress bar; a permanent
full filesystem path; `Add Game…` printed inside the cartridge; a giant empty
tray; more than ~25 px unexplained bottom whitespace; a 360+ px scale selector;
visible ruled-paper streaking; a status strip visually heavier than the
cartridge mechanism; Install text detached from its circular button; or the
hand-drawn toolbar pictograms.

Compare the visual hierarchy in this order: toolbar first, then cartridge rack
→ engraved transfer groove → SD card as the main object, then the compact
Display control, then the graphite status strip. If the eye goes to the strip
or to a giant grey rectangle before the cartridges, the hierarchy is wrong.
The gate also requires: the fixed 56 px status baseline, three cartridges that
never resize or overlap, pixel-sharp HG/SS/PT icons, an SD card that never
shifts, stationary near-invisible metal grain, and blue/green reserved for
selection/readiness/success.

Headless tests cover dispatch, the stable game order, the three-candidate cap,
compositor cache invalidation, the scale mapping/availability, hook survival in
both SVGs, the fixed 56 px status baseline at four display scale factors, the
layout geometry (680 px row, 460 × 200 rack, 42 px connector, 56 px status),
the single `status-progress` selector, the absence of `channel-progress`, the
absence of rectangular dim overlays, and the absence of a second log pane.
They cannot prove native panels, Explorer drops, the inactive-window toolbar,
or actual rasterisation quality; those stay manual checks.
