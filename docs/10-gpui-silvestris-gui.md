# Johjoh's GUI: GPUI + Silvestris appliance

This document describes the implemented GUI. The product contract is
`docs/20-appliance-ui.md`; where the two disagree, that document wins.

## Pin and ownership

- Silvestris is pinned to the exact reviewed revision `d575f34…`
  (`devel/sil-cocoa-fixture`); GPUI stays on Zed commit
  `6b720973…`, Rust 1.98.1. Never use a moving branch.
- `johjoh-gui` is the only crate that depends on `gpui`, `gpui_platform` and
  `silvestris`. CLI and core remain headless. The GUI calls `johjoh-core`
  directly and never shells out to the CLI.
- Silvestris owns window chrome, toolbar, buttons, panels, sheets, focus and
  the theme. Johjoh owns its domain state, the device-deck drawings, file-drop
  policy and the worker boundary. Do not fork or re-implement a Silvestris
  control. Read the pinned `docs/consumers.md` and `docs/testing.md` before
  changing framework-facing code.

## Window and composition

One fixed Aqua-Light utility window, about 840×600 logical px. `silvestris::init`
is called with `ThemePreference::explicit(ThemeId::AQUA_LIGHT)` before the
window opens; there is no theme switcher and no dark mode. A real
`toolbar::Toolbar` is mounted through `WindowFrame::toolbar_component` and
uses `ToolbarDisplayMode::IconAndLabel` with exactly two command-backed,
non-customizable pictorial toggles: `view.install` and `view.log`. Install is
selected at startup; clicking the selected page is a no-op. Their 32×32 icons
are supplied by `ConsumerArtwork::with_state` so normal, selected, pressed,
inactive and disabled states all behave.

The body is one appliance surface, not a two-column form:

```text
┌──────────────────────────────────────────────────────────┐
│ Install   Log                         (pictorial toolbar)│
├──────────────────────────────────────────────────────────┤
│  ┌── cartridges (≈500) ──┐  ──connector──  ┌─ SD (≈220)─┐ │
│  │ [cart] [cart] [add]   │                │  SD CARD   │ │
│  └───────────────────────┘                └────────────┘ │
│  ┌──────────── recessed graphite status ───────────────┐ │
│  │ ● Ready to install                                 │ │
│  └────────────────────────────────────────────────────┘ │
│                                          ( Install )     │
└──────────────────────────────────────────────────────────┘
```

Geometry: 18 px body inset, 12 px major vertical gaps, deck ≈330 px tall,
≈40 px connector, status display 72–80 px, Install lower-right. The decks,
cartridges, SD card and connector are app-owned drawings sized for their
slots; the surrounding chrome stays quiet. See `src/artwork.rs` and
`src/views/install.rs`.

## State and files

The old all-in-one `main.rs` is split deliberately:

- `main.rs` — initialization and window creation only.
- `app.rs` — `Johjoh` state and actions.
- `commands.rs` — the `CommandRegistry` and toolbar command ids.
- `views/install.rs`, `views/log.rs` — the two pages.
- `artwork.rs` (`artwork/`) — toolbar pictograms, cartridges, SD card,
  connector, status readout and logo.
- `image.rs` — in-memory `Rgba8Image` → GPUI image adapter (no temp PNG).
- `worker.rs` — off-thread jobs (unchanged boundary).

There is no `ArtMode`, `PackageKind`, `Layout`, `latest_release` flag or
`generic_games` field. `Johjoh` holds only: loaded game rows (each with its
verified `Inspection`, including the in-memory icon), destination, active
page, worker state, bounded log entries and the last outcome. User-visible
states are exactly `empty`, `checking`, `ready`, `installing`, `success`,
`failure`.

## Files and drops

Both ROM entry points call the same `add_roms()` implementation:

- Silvestris `OpenPanel` in Choose mode, files enabled, directories disabled,
  multiple selection enabled, `.nds` extension policy, titled **Choose Game
  ROMs**.
- `ExternalPaths` drops on the cartridge area. Directories and unsupported
  extensions are rejected before a worker is launched.

Accepted paths go through `johjoh_core::inspect::verify` and then
`inspect::describe`. The decoded 32×32 banner icon is nearest-neighbour
scaled to exactly 64×64, converted in memory to a GPUI image and drawn once at
that size — never bilinear-filtered, never written to disk. The icon stays
hidden until the ROM passes the hash allowlist. Replacing a game with a newly
verified ROM replaces that game's row.

The SD-card drawing is the destination affordance: clicking it opens a
directory-only `OpenPanel` in window-associated Choose mode. It shows the
folder/volume name with one truncated secondary path line; it never claims a
card was detected. Only one panel is open at a time. Log's **Save Log…** uses
`SavePanel` in a sheet attached to the window.

## Install and operation state

Install is enabled only with at least one verified ROM, no checking/failed
ROM, a chosen destination and no active job. It builds one fixed
`BuildRequest` and starts one worker job for every loaded game. Before
starting, a `plan` conflict shows one Silvestris alert sheet — *"Johjoh is
already installed here. Replace Johjoh's existing files?"* — whose Replace
answer sets `overwrite_generated` for that operation only. Cancel writes
nothing.

During the job the deck stays recognizable but subdued; status and progress
take over. Stage events map to concise text (`FetchRelease` →
"Downloading the latest Kohjoh release…", `ParseNitroFs` → "Reading game
data…", `WritePak` → "Writing SoulSilver game data…", `ComposeTitle` →
"Making HOME Menu artwork…", `AssembleCia` → "Building the HOME Menu
forwarder…", `InspectCia` → "Checking the forwarder…", `Commit` →
"Installing files…"). A determinate `ProgressIndicator` is used only when a
stage supplies a total; otherwise it is indeterminate. Cancel replaces
Install; the core's token and rollback remain authoritative.

`worker.rs` keeps all hashing, downloading, rendering, PAK writing, tool
execution and commit off the render thread. Input cannot change during an
active job, and `running` is cleared exactly once on Done/Lost/error.
Switching to Log does not interrupt the job.

## Log

Log is a secondary page: one recessed `Well` with the theme's mono font,
chronological stages, release tag, verification result, outputs and errors.
Paths are shown as filenames where possible. Only **Copy** and **Save Log…**
sit at the bottom; there is no Clear, filter, level or console. Activity is a
bounded `VecDeque` (≤1000 lines), not just the latest event.

## Testing

Use `silvestris::test_support::Scenario` with stable debug selectors for
scenario tests (initial page, keyboard reachability, disabled Install,
checking/failed ROMs, double activation, cancel, Log during install, conflict
cancel/replace, success retention, panel wiring, toolbar states). Headless
scenarios prove dispatch and layout, not native dialogs, Explorer drops or
font rasterisation; those belong in the visual/platform gate. Check the UI at
100%, 125%, 150% and 200% and in the inactive-window state.
