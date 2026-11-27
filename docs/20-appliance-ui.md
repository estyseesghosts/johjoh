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

- `empty`: subdued cartridge silhouette, `Drop ROM` caption, dim SD card,
  neutral status text, Install disabled.
- `checking`: neutral cartridge(s), short status text, Install disabled.
- `ready`: real ROM icons on verified cartridges, destination chosen, blue
  connector, Install enabled.
- `installing`: deck stays recognizable but visually subdued; the single
  progress indicator dominates the action area; Install is replaced by Cancel.
- `success`: green connector, `Installed N games.`, cartridges and destination
  stay loaded; the app stays/returns on Install with toolbar state in sync.
- `failure`: one short recovery sentence on the primary line, full detail in
  Log; cartridges and destination stay loaded.

## 3. Visual contract (this is the binding specification)

This section supersedes the visual prescriptions in
`docs/22-appliance-ui-refine.txt`, which is retained only as historical
record. The product and operational contract above still wins on behaviour.
Silvestris and GPUI are frozen: all work is local to `crates/johjoh-gui`.

- Fixed Aqua-Light utility window, **800 × 480 logical px**, fixed-size; the
  same frame is used by Install and Log. The only toolbar destinations are
  **Install and Log**, with the supplied NDS-cartridge and `console.png`
  pictograms at 32 × 32. Their selected appearance is a shallow Johjoh-local
  inset, not Silvestris's dark textured bevel.
- **One continuous metal chassis.** Johjoh owns one material renderer: an
  opaque body surface in `app.rs` beneath the selected page, plus a transparent
  toolbar grain overlay and a one-device-pixel separator cover inside the
  `WindowFrame::toolbar(element, height)` wrapper. The cover's colour comes
  from the active/inactive Silvestris chrome token at the toolbar's bottom
  edge; there is no separate body top rule. The body material transitions
  gently from that boundary into `#D5D8DA` / `#C8CCCE` / `#B7BBBE` with fine
  deterministic horizontal grain. The pinned `WindowFrame` cannot paint one
  texture behind the native title bar; that limitation is recorded in
  `docs/SILVESTRIS-UPGRADE-TICKET.MD` and is not papered over with a claim of
  exact continuity.
- Visual hierarchy: pictorial toolbar → cartridge objects → engraved transfer
  arrow → SD card → compact display row → unboxed action area. No giant
  bordered tray, no dark status rectangle, no cards inside cards, no second
  log pane and no two-column dashboard.
- The device row and display row share a **690 px-wide centered parent**. The
  device row is **210 px** tall and contains exactly, in order: **460 px**
  invisible rack region, **14 px** gap, **52 px** transfer arrow, **14 px**
  gap, **150 px** SD device. The rack holds three fixed **140 × 140 px**
  cartridges with **10 px** spacing, left-anchored so slot positions never
  move. Captions share one baseline beneath each cartridge. Authored shadows,
  not a rectangle, separate devices from the chassis.
- The transfer pictogram is one **52 × 14 px** engraved directional arrow:
  continuous shaft, triangular head, restrained dark/light shading. State
  colours are neutral grey, Aqua blue, subdued blue while installing and
  green on success. It is never a bar, a text glyph or a progress control.
- The display row is ~**52 px** high. HG/SS show the active segmented control
  at **63 px per segment** (`1×`, `1.25×`, `2×`, default `1.25×`). Mixed
  Kohjoh/Sinjoh shows the same control plus only `Applies to HeartGold and
  SoulSilver only.` Platinum-only shows the static sentence `Platinum uses
  its standard display.` instead of a disabled control; an empty selection
  reserves the same height without a dead selector. `Sinjoh scaling isn't
  available yet.` must never appear in the UI.
- Beneath that, an **unboxed 56 px** action region sits directly on the metal:
  status text left, secondary text beneath it in smaller theme text, the single
  ~110 px progress indicator and the one action group right. Install is a
  labelled `InstallerContinue` control with `.default_button(true)` when
  enabled; during install it becomes Cancel; after success a small
  `Open Folder` sits immediately to its left. No lamp, charcoal fill, outer
  border, inner bevel or separate footer.
- Canonical artwork remains the authored SVGs plus `console.png`. Transparent
  assets are dimmed by **image alpha only**. The SD destination name is fitted
  before insertion into the SVG label with a deliberate middle ellipsis; the
  full path is available in the card's tooltip/accessibility label and in Log,
  never as a second visible line.
- Text uses the bundled Aqua roles only: regular UI text, smaller secondary
  text, monospace for Log. Status grammar uses one formatter:
  `Installed 1 game.` / `Installed 2 games.` / `Installed 3 games.`.
- HIG-09 spacing baseline: 8 px between closely related controls, ~12 px
  around groups, 18 px body margins. Blue/green is reserved for
  readiness/success; no emoji, fake titlebar, animated grain or repeated
  high-contrast stripes.

### Locked visual rules for this pass

1. One chassis surface across toolbar and body; only a one-device-pixel
   boundary cover, never a thick bevel or dark rule.
2. No rectangle around the cartridge rack, and no status box or lamp.
3. No permanent filesystem path below the SD card; fitted label + tooltip/Log.
4. No rectangular backgrounds behind transparent SVGs, in any state.
5. Exactly one progress indicator (`status-progress`).
6. `Add Game…` is the caption under the blank cartridge, never inside it.
7. No dead/disabled scaling selector or unfinished feature message.
8. Install and Log are the only toolbar modes, both using supplied artwork.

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
capture these states in the fixed 800 × 480 window: empty, one verified game,
HG+SS, all three games, Platinum only, mixed Kohjoh/Sinjoh, installing,
success, failure, Log and inactive window. Capture empty and populated states
at 100%, 125%, 150% and 200% display scaling; at least one capture must show
the toolbar/body boundary at actual pixel resolution.

Reject the pass if any of these remain: a hard toolbar/body seam, a large
cartridge rectangle, a dark status bar, competing button styles, unreadable
controls, abruptly clipped destination text, an obviously unfinished transfer
arrow, more than one progress bar, or hand-drawn toolbar pictograms. The eye
must reach the game cartridges before the action area.

Headless tests cover dispatch, the stable game order, the three-candidate cap,
compositor cache invalidation, the scale presentation, pluralization, SD label
fitting, hook survival in both SVGs, the 56 px action region, the 690 px row
with a 52 px arrow, the single `status-progress` selector, canonical artwork,
page/toolbar synchronization and the absence of a second log pane. They cannot
prove native panel behaviour, drag-and-drop, inactive chrome or rasterisation
quality; those stay manual checks and no design is accepted from tests alone.
