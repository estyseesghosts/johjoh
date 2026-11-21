# Native GUI with GPUI + Silvestris (no egui)

## Grounded API baseline

Silvestris at `estyseesghosts/silvestris` branch `source-list-shell` SHA `d1db8f0c6cbe80e80fb1dfebbb5c78990d2b9265`:

- Workspace pins Rust `1.98.1` and GPUI Zed commit `6b720973027999bae402df23d469026f4cced988`.
- Consumer entry point: **call `silvestris::init(theme_preference, cx)` before window creation** (registers bundled fonts, theme state, text editing bindings).
- Open windows via `silvestris::chrome::window_options` / `open_window`, compose with `WindowFrame`; use `Shell` where appropriate.
- `silvestris::controls` currently contains `Button`, `RadioGroup`, `ProgressIndicator`, `TextField`, `Notice`, `Checkbox`, `ComboBox`, `PopupButton`, `SegmentedControl`, other helpers. Look at actual crate source before writing constructors.
- Theme is active through `silvestris::ActiveTheme` and switchable via `set_theme_preference`; 4 themes Aqua Light/Dark + Geist Light/Dark.
- Its library README explicitly states API is still evolving and native macOS/Linux validation is open. **Do not assert cross-platform parity without tests.**
- Sample consumer `crates/silvestris-demo/src/bin/explorer.rs`, gallery at `crates/silvestris-demo/src/bin/gallery.rs`; read these for correct state management, keybindings and window composition.

## Proposed single-window layout

```text
┌──────────────────────────────────────────────────────────┐
│ Game Packager                      Settings · Help       │
├──────────────────────────────────────────────────────────┤
│ Game ROM                                                 │
│ [ Drag .nds here or Browse…                          ]   │
│ Pokémon SoulSilver (USA) · verified                      │
│                                                          │
│ HOME Menu appearance                                    │
│ (•) Original icon, localized title & composed title art  │
│ ( ) Kohjoh/Sinjoh programmer art                         │
│                                                          │
│ Packaging                                                │
│ (•) Complete SD card files + forwarder CIA               │
│ ( ) Forwarder CIA only                                   │
│ ( ) Game data only                                       │
│                                                          │
│ Destination [ C:\Users\...\SD\                      ] […] │
│                                                          │
│ [ Show details ▾ ]         [ Build Package ]             │
├──────────────────────────────────────────────────────────┤
│ Building title scene: Ho-Oh model…  ███████░░░  67%      │
└──────────────────────────────────────────────────────────┘
```

The window should remain simple: no sidebar by default, no application-level developer tools, no file-manager clone, no splash-screen wizard. Use `WindowFrame` for native/custom window chrome; a simple centered column of Silvestris controls is sufficient. `Shell` can be used if a later version adds a persistent title preview/inspector, but the v1 GUI does **not** need Lotus's two-pane sidebar layout.

## State model

```rust
struct UiState {
    selected_roms: Vec<PathBuf>,
    inspection: Option<InspectionSummary>,
    art_mode: ArtMode,
    output_kind: PackageKind,
    destination: Option<PathBuf>,
    running: Option<JobId>,
    progress: Option<ProgressEvent>,
    error: Option<UiError>,
    show_details: bool,
    theme: ThemePreference,
}
```

Keep `BuildRequest` immutable once execution begins. File selection/drag-drop changes must not mutate an active job; disable build actions or queue explicit new jobs. `Core` owns validation and filesystem changes; UI owns display/interaction state only. Persist only safe preferences (theme, destination preference with consent, last output kind) and avoid persisting full paths to users' ROMs unnecessarily.

## Widget mapping: concrete Silvestris API targets

- **Browse, Build, Cancel, Open output**: `silvestris::controls::Button::new(id,label)`, `on_click`, appropriate `ButtonStyle` and `ControlSize`. Use `disabled(true)` until required state is valid.
- **Original/Programmer, Full/CIA/Data**: `RadioGroup::new(id,label, Vec<RadioOption>)`, `.selected(Some(index))`, `.on_select(...)`. Bind to strongly typed enum state; avoid the unrelated count of named games changing radio indices.
- **Progress**: `ProgressIndicator::new(id,label, Some(fraction))`; for unknown fraction use `None`/indeterminate mode. Stage text next to it; never claim a percentage when no stage total is known.
- **Error notices**: `Notice`/`notice::error_banner`, plus expandable details. Present actionable text without raw stack traces by default.
- **Text fields**: `controls::text_field` for editable destination; prefer native OS file-dialog selection to avoid invalid path entry. Remember `silvestris::init` registers editing keybinds.
- **Preferences**: use `ThemePreference` + `set_theme_preference`, ensure theme switch doesn't destroy current selection/progress/job identity.

These APIs were inspected in current source; exact signatures can change. Pin to the source commit and compile against it. Do not invent a public `FilePicker`/`DropZone` component that Silvestris currently doesn't expose. Build a tiny app-owned drop target and native OS file/folder dialog adapter if needed, perhaps using `rfd` or GPUI platform methods after verifying Windows/macOS/Linux behavior.

## Background processing

- ROM hashing, PAK streaming, model rendering, makerom/bannertool and output verification execute **off the GPUI UI thread**. No synchronous `std::process::Command::output()` in `Render` or click callback.
- Worker threads/tasks send typed progress over a bounded channel to the UI; schedule state updates through GPUI's async context/task facilities consistent with the exact pinned GPUI commit. Avoid unbounded event queues from per-file progress.
- Cancellation sends a token and kills/reaps child packaging processes. Ensure cancellation cannot leave corrupted output or live external child processes.
- Simultaneous jobs for different games can be planned, but simplest v1 UI serializes jobs to avoid SD output collisions; CLI may allow batching through a sequential stage queue.
- Preview bitmap is a `ComposedScene` rendered to GPUI at 1:1 or pixel-preserving nearest filtering; the preview is produced **by the same core path** as CIA, not separate GUI recomposition.

## UX details

- File drop of `.nds` triggers quick header read followed by async hash verification; display unverified/pending state clearly until hash confirms.
- Multiple games: show compact queue rows with game name, source validated state, build state and conflict indicator. Do not require a sidebar for three rows.
- Original artwork mode is disabled for generic CIA with no ROM; if selecting generic-only wizard, select game from a compact game selector.
- Do not show title preview generated from original art until verified and composed; if pending, show neutral placeholder text. Never ship Nintendo preview thumbnails with app.
- Error messages: invalid ROM hash, invalid title NARC, unsupported revision, makerom failure, disk full, insufficient permissions, corrupted output, mismatch with release manifest; each has distinct recovery advice.
- Text should clearly say **"forwarder CIA"** and **"requires matching .3dsx + game data"**. Never promise a self-contained install.
- No default online updater/telemetry; if later added, explicit opt-in and separate manifest trust chain.

## Native platform testing

- **Windows:** High DPI at 100%, 125%, 150%, 200%; Windows 11 light/dark; drag-drop from Explorer; file dialogs; Unicode file paths; no console window in GUI process; do not print raw paths on splash.
- **Linux:** X11 + Wayland, file chooser/portal, font fallback, desktop entry, permissions, bundled makerom/bannertool executable bit, a clean machine outside Rust dev environment.
- **macOS:** Arm64 and x86_64 (or universal if practical), native file dialogs, app bundle resource lookup, quarantine/notarization where release policy permits, theme changes and dock behavior.
- **All:** cancellation, theme switching mid-build, resizing, keyboard-only navigation, focus handling, restart after failed process, progress at unknown totals, no freezes under 128 MiB streaming input.

## Clear GUI/non-GUI boundary

`gamepack-gui` is the **only** crate to depend on `gpui`, `gpui_platform` and `silvestris`. CLI must build and run headless without loading libwayland/X11 display code or fonts. Shared `gamepack-core` returns errors/events as plain Rust data.
