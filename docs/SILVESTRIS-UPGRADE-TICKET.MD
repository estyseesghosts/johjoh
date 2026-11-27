Johjoh is a good candidate for moving now, but I would treat this as **two migrations**:

1. move from the old Silvestris pin to the new Silvestris runtime without changing Johjoh’s structure;
2. then adopt the pieces the new Silvestris now provides, especially `GroupBox` and the testing harness.

Johjoh currently pins Silvestris at `d1db8f0c6cbe80e80fb1dfebbb5c78990d2b9265`. The current `devel/sil-cocoa-fixture` head is `0d5cc609171992d003994c8d8fd44b014b4d0b94`, **88 commits later**. GPUI is still `6b720973027999bae402df23d469026f4cced988`, and Rust is still 1.98.1, so this is fortunately **not** a GPUI migration at the same time. [Johjoh Cargo.toml](https://github.com/estyseesghosts/johjoh/blob/master/Cargo.toml) · [Silvestris head](https://github.com/estyseesghosts/silvestris/commit/0d5cc609171992d003994c8d8fd44b014b4d0b94) · [Silvestris changelog](https://github.com/estyseesghosts/silvestris/blob/devel/sil-cocoa-fixture/CHANGELOG.md)

## What Johjoh consumes today vs. what Silvestris is now

Johjoh's GUI is quite narrow. `johjoh-core` owns all the important application behavior; only `johjoh-gui` knows about GPUI or Silvestris. That boundary should stay exactly as it is. [johjoh-gui Cargo.toml](https://github.com/estyseesghosts/johjoh/blob/master/crates/johjoh-gui/Cargo.toml)

Today Johjoh uses:

| Area | Johjoh today | New Silvestris |
|---|---|---|
| startup | `silvestris::init(...)` | same API, now also installs modal-session handling |
| window | `fixed_window_options` + `open_window` | still supported; higher-level `WindowRole` system now exists |
| frame | `WindowFrame::new().fixed_size().bottom_bar()` | still supported; now also supports roles and edited state |
| buttons | `Button`, `ButtonStyle`, default button | same API, substantially improved behavior/painting |
| radio | `RadioGroup` | same API, improved keyboard/focus and measured Aqua rendering |
| checkbox | `Checkbox`, `CheckState` | same API, measured rendering and improved interaction |
| disclosure | `Disclosure` | same API, now animated and better keyboard-accessible |
| progress | `ProgressIndicator` | same constructor, entirely upgraded rendering/animation |
| notices | `notice::error_banner` | effectively unchanged |
| theme | direct `cx.theme()` token reads | still supported |
| groups | Johjoh's own `group()` | **now should be `controls::GroupBox`** |
| file picker | raw GPUI `prompt_for_paths` | still app-side; Silvestris gap remains |
| drag/drop | raw `ExternalPaths` | still app-side; Silvestris gap remains |
| ROM rows | hand-built GPUI rows | still app-side for now |
| status strip | hand-built GPUI | still app-side for now |

Silvestris itself has become much larger around Johjoh. It now has commands/responder chains, model bindings, preferences storage and migrations, window roles, document controllers, application lifecycle, transient surfaces, modal sessions, shared text editing, undo, new container controls, testing infrastructure, and deterministic visual goldens. Most of that does **not** mean Johjoh needs to rewrite itself to use it. [consumer guide](https://github.com/estyseesghosts/silvestris/blob/devel/sil-cocoa-fixture/docs/consumers.md)

The Silvestris gap register explicitly identifies Johjoh's remaining bespoke pieces. It already points `group()` at `GroupBox`, while the ROM rows, path prompts, status strip, error-advice presentation and OS drops still have open framework gaps. Johjoh issue #4 is specifically the `GroupBox` adoption issue. [gap register](https://github.com/estyseesghosts/silvestris/blob/devel/sil-cocoa-fixture/docs/consumers.md#gap-register) · [Johjoh #4](https://github.com/estyseesghosts/johjoh/issues/4)

## The migration I would actually do

1. **First commit: pin only.** Change:

   ```toml
   silvestris = {
       git = "https://github.com/estyseesghosts/silvestris",
       rev = "d1db8f0c6cbe80e80fb1dfebbb5c78990d2b9265"
   }
   ```

   to:

   ```toml
   silvestris = {
       git = "https://github.com/estyseesghosts/silvestris",
       rev = "0d5cc609171992d003994c8d8fd44b014b4d0b94"
   }
   ```

   Leave these exactly alone:

   ```toml
   gpui = {
       git = "https://github.com/zed-industries/zed",
       rev = "6b720973027999bae402df23d469026f4cced988",
       default-features = false
   }

   gpui_platform = {
       git = "https://github.com/zed-industries/zed",
       rev = "6b720973027999bae402df23d469026f4cced988",
       default-features = false
   }
   ```

   And leave `rust-toolchain.toml` at 1.98.1.

   Regenerate `Cargo.lock`. Do **not** use `branch = "devel/sil-cocoa-fixture"` in Johjoh: Silvestris's consumer contract specifically wants exact revisions.

   Based on the current source API, essentially everything Johjoh currently calls is still present with compatible signatures: `fixed_window_options`, `open_window`, `WindowFrame::fixed_size`, `Button`, `RadioGroup`, `Checkbox`, `Disclosure`, `ProgressIndicator`, `ActiveTheme`, `ThemePreference`, etc.

   I would therefore expect the pin-only change to be small.

2. **Second commit: replace Johjoh's fake group boxes.** This is the meaningful adoption change.

   Johjoh currently has:

   ```rust
   fn group(cx: &App) -> gpui::Div {
       let t = cx.theme();
       div()
           .flex()
           .flex_col()
           .gap(px(6.))
           .p(px(10.))
           .rounded(px(4.))
           .border_1()
           .border_color(hsla(t.colors.group_border))
           .bg(hsla(t.colors.group_fill))
   }
   ```

   That should disappear. Silvestris now has a measured Aqua `GroupBox` with proper top/bottom/side treatment rather than one generic CSS-style border.

   Import:

   ```rust
   use silvestris::controls::GroupBox;
   ```

   For the ROM box, migrate conceptually from:

   ```rust
   group(cx)
       .child(heading("Game ROMs", cx))
       .child(...)
   ```

   to:

   ```rust
   GroupBox::new("roms")
       .title("Game ROMs")
       .child(
           div()
               .flex()
               .flex_col()
               .gap(px(6.))
               .child(...)
       )
   ```

   The wrapper is important. `GroupBox` owns the box material and padding, but it does **not** reproduce Johjoh's old `.gap(px(6.))` automatically.

   `render_destination` maps cleanly the same way:

   ```text
   group()
       heading("Destination")
       ...
   ```

   becomes approximately:

   ```text
   GroupBox("destination")
       title("Destination")
       content wrapper
   ```

   `render_options` needs more care because one old box currently contains two logical headings:

   ```text
   HOME Menu appearance
   [radio group]

   Packaging
   [radio group]
   ```

   I would **not split it into two boxes during the migration**. That is a layout redesign. Use a title-less `GroupBox` and retain the two internal `heading()` calls initially.

   The successful-build result is similar: use a title-less `GroupBox`, because `"Package built and verified"` is currently deliberately green. A `GroupBox::title()` uses standard group-title typography and colour.

   Keep `heading()` and `caption()` for now. Silvestris explicitly records those as still-unsolved Johjoh typography roles.

3. **Do not blindly migrate the main window to `WindowRole`.** This is the biggest architectural trap I see.

   New Silvestris encourages:

   ```rust
   open_role(WindowRole::..., ...)
   ```

   and:

   ```rust
   WindowFrame::new(...).role(role)
   ```

   instead of manually combining window options.

   But none of the current roles is actually Johjoh.

   `Document` is resizable. `Utility` is resizable. `Panel` is wrong. `Preferences` happens to have similar fixed-window mechanics but Johjoh is not a preferences window. `Dialog`, `Assistant` and `About` remove minimize and have different ownership semantics. [WindowRole source](https://github.com/estyseesghosts/silvestris/blob/devel/sil-cocoa-fixture/crates/silvestris/src/window_role.rs)

   Johjoh currently gets:

   ```rust
   fixed_window_options("johjoh", bounds, cx)
   ```

   plus:

   ```rust
   WindowFrame::new("johjoh").fixed_size()
   ```

   That gives the single-purpose main application window the behavior Johjoh currently expects.

   **Keep that for this migration.**

   Do not label the application as `WindowRole::Preferences` merely because its resize/minimize/zoom behavior is similar. Window roles now affect more than paint: placement, ownership, title-bar policy and eventually persistence behavior are all attached to the role.

   I would instead file a Silvestris gap later if we decide a fixed-size main application/utility window is a reusable concept.

4. **Keep Johjoh's lifecycle simple for now.** New Silvestris has `AppDelegate`, coordinated quit, document close decisions and activation tracking. Johjoh does not currently need most of that.

   Its important shutdown behavior is:

   ```rust
   impl Drop for Johjoh {
       fn drop(&mut self) {
           if let Some(r) = &self.running {
               r.cancel.cancel();
           }

           for r in &self.roms {
               r.cancel.cancel();
           }
       }
   }
   ```

   That is app policy and should remain.

   Its existing:

   ```rust
   cx.on_window_closed(|cx, _| {
       if cx.windows().is_empty() {
           cx.quit();
       }
   });
   ```

   is also perfectly reasonable for the current one-window application.

   `chrome::open_window` now reports activation to Silvestris's lifecycle system **if a lifecycle delegate has been installed**. Without one, it is inert. So simply moving the pin does not suddenly change Johjoh's shutdown model. [lifecycle](https://github.com/estyseesghosts/silvestris/blob/devel/sil-cocoa-fixture/crates/silvestris/src/lifecycle.rs)

   I would not introduce `QuitCoordinator` here. Johjoh has no dirty document model. A build in progress is a job, not an unsaved document.

5. **Audit the controls for behavioral changes rather than rewriting them.** `render_options`, `render_destination`, `render_outcome` and `render_action` can largely stay structurally identical. The callbacks still match.

   The important differences are behavioral.

   `RadioGroup` now owns proper arrow navigation through enabled items and enters the group as one tab stop. That is better for Johjoh's two radio groups.

   `Checkbox` now has measured states and better focus/keyboard behavior.

   `Disclosure` now animates its triangle unless reduced-motion is active and supports keyboard collapse/expand.

   `ProgressIndicator` has been substantially rewritten. `None` still means indeterminate, so this Johjoh code remains semantically correct:

   ```rust
   ProgressIndicator::new(
       "build-progress",
       "Build progress",
       f,
   )
   ```

   but the indeterminate case is now the measured Snow Leopard barber-pole presentation rather than the old approximation.

   Buttons have perhaps the most visible change. `Build Package` is already:

   ```rust
   Button::new("build", "Build Package")
       .default_button(true)
   ```

   The new control paints and animates the default button properly. It also owns a focus handle and keyboard press feedback. This is one of the places where we need to test rather than mechanically assume equivalence. [Button source](https://github.com/estyseesghosts/silvestris/blob/devel/sil-cocoa-fixture/crates/silvestris/src/controls/button.rs)

## The visual regressions I would expect

The fixed 600×760 window makes visual changes more consequential.

The old `group()` uses 10 px padding. The new `GroupBox` defaults to 12 px plus the painted edge clearance. Each group therefore loses a few pixels of usable horizontal space and becomes slightly taller. Text that currently fits on one line may wrap. Johjoh already has vertical scrolling, so this should not break the application, but it can alter how much of the UI fits above the fold.

The new `GroupBox` title is small system text and deliberately **not bold**. That will look different from Johjoh's current semibold `heading()`.

Silvestris also added device-pixel snapping across its painters. At 125%, 150%, 175% and 200%, borders and controls can move by a physical pixel relative to the old build. That is intentional, but it means old screenshots are not useful as pixel baselines.

Radio buttons, checkboxes, progress bars, disclosure triangles and default buttons were all remeasured against 10.6 references in the intervening commits. A UI that compiles identically will still look noticeably different.

## One interaction issue worth watching closely

Johjoh has its own global Tab machinery:

```rust
gpui::actions!(johjoh, [FocusNext, FocusPrevious]);

cx.bind_keys([
    gpui::KeyBinding::new("tab", FocusNext, Some(CONTEXT)),
    gpui::KeyBinding::new("shift-tab", FocusPrevious, Some(CONTEXT)),
]);
```

and the root handles those with:

```rust
.on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
.on_action(|_: &FocusPrevious, window, cx| window.focus_prev(cx))
```

That can stay, but the focus topology inside Silvestris controls is better defined now.

I would explicitly check the sequence:

```text
Choose ROMs
art radio group
packaging radio group
generic checkboxes, when visible
Choose destination
overwrite
Build
```

Disabled controls should disappear from the tab order. A radio group should occupy one tab position, with arrow keys moving inside it.

This is exactly the kind of thing that previously worked accidentally and can change when a toolkit gets more Cocoa-like.

## Add consumer tests while moving

This is one new Silvestris feature I would adopt immediately.

Johjoh currently has no meaningful GPUI/Silvestris interaction harness. New Silvestris provides `test_support::Scenario`. Add the feature only for GUI tests:

```toml
[dev-dependencies]
silvestris = { workspace = true, features = ["test-support"] }
```

Then give Johjoh stable selectors and cover its state transitions.

I would test empty startup, disabled Build, tab order, radio keyboard movement, overwrite toggling, generic-CIA game selection, running-build state, Cancel replacing Build, indeterminate versus determinate progress, success state, failed state, disclosure expansion and closing the window while a fake job is active.

Do **not** try to make the headless harness prove native file dialogs, Explorer drag/drop, DWM controls or rasterization. Silvestris's own testing docs explicitly separate those. [testing guide](https://github.com/estyseesghosts/silvestris/blob/devel/sil-cocoa-fixture/docs/testing.md)

## Things I would deliberately *not* adopt yet

The new command/responder system is useful, but Johjoh currently has no application menu, toolbar command duplication or meaningful shortcut set. Turning every button into a `CommandDescriptor` during this migration adds complexity without solving a current problem.

The new preferences store is also unnecessary until Johjoh actually decides what should persist.

The document/undo/text stack has essentially nothing to do with Johjoh.

The transient/modal stack will become useful if Johjoh adds confirmation sheets or richer popovers, but `silvestris::init()` already installs the modal machinery. We don't need to restructure anything now.

And we should **not** replace `prompt_for_paths`, `ExternalPaths`, the custom ROM rows or `render_bottom` with invented abstractions. Silvestris itself still records those as open Johjoh gaps.

## The source changes I expect

The actual migration should therefore remain surprisingly contained:

```text
Cargo.toml
    bump exact Silvestris revision
    keep GPUI revision
    update comment

Cargo.lock
    regenerate

crates/johjoh-gui/Cargo.toml
    optionally add Silvestris test-support for tests

crates/johjoh-gui/src/main.rs
    import GroupBox
    remove group()
    convert four group() call sites
    otherwise leave controls/state/worker integration alone

docs/10-gpui-silvestris-gui.md
    replace the obsolete d1db8f0 baseline
    document new consumer contract
    document GroupBox
    record that window roles do not yet describe Johjoh's main window
    point at current consumer guide/testing docs
```

I would **not** use this migration as an excuse to refactor the 29 KB `main.rs`, redesign the options layout, add menus, add preferences, or move job ownership. Those can happen independently.

### Main regression traps

The biggest one is assuming “it compiles” means the migration is done. The API surface Johjoh uses has remained unusually compatible, while the rendering and interaction behavior underneath it has changed a lot.

The second is converting every new Silvestris feature simply because it exists. In particular, forcing Johjoh into `WindowRole::Preferences` would be architecturally worse than retaining `fixed_window_options`.

The third is converting `group()` to `GroupBox` without preserving child spacing. `GroupBox` does not reproduce Johjoh's `.gap(px(6.))`, so blindly replacing the constructor will compact the contents.

The fourth is changing the fixed window size at the same time. Keep 600×760 initially. See what the new measured controls do to it first.

The fifth is adding lifecycle coordination while leaving `Drop` cancellation unchanged without deciding which layer owns build shutdown. Current behavior is simple and deterministic; don't create two shutdown paths.

Finally, don't point Johjoh at the moving branch. Pin `0d5cc609…`, and move that pin deliberately later.

One verification caveat: Silvestris records Johjoh as having passed its consumer build check against earlier candidate revisions, and the current APIs Johjoh uses are still present at `0d5cc609`. The repository's recorded check predates some of the November 24 M2 fidelity commits, though, so I would still make **pin-only `cargo check -p johjoh-gui` the first migration commit/gate**, rather than treating today's latest head as already proven by that older consumer-check record. [consumer build-check record](https://github.com/estyseesghosts/silvestris/blob/devel/sil-cocoa-fixture/docs/consumers.md#build-check)

## Deferred: one material behind title bar, toolbar and body (recorded 2026-11-27)

Johjoh deliberately remains pinned to Silvestris
`d575f34cb7472f86015c7421998464ea6247ec81`; this pass does not edit, patch,
vendor or upgrade Silvestris. The limitation is in the pinned implementation:

- `crates/silvestris/src/chrome.rs` (`WindowFrame::render`, around lines
  390–486) paints the title and labelled toolbar as one band with
  `paint::chrome(...)` and mounts the consumer toolbar only inside an
  absolutely positioned child of that band.
- `crates/silvestris/src/paint.rs` (`chrome`, around lines 182–225) paints the
  chrome gradient, a highlight row and a dark separator at the band's bottom
  edge using the theme chrome tokens (`crates/silvestris-core/src/aqua.rs`
  lines 650–663: active fill ends `#A7A7A7`, separator `#515151`; inactive
  ends `#D8D8D8`, separator `#9D9D9D`).
- `WindowFrame::toolbar(element, height)` accepts a consumer element, but no
  public API lets a consumer paint *behind* the chrome band or suppress only
  its own separator. `toolbar_component`/`ToolbarIconButton` also hard-code
  the dark textured selected bevel.

Johjoh's local workaround uses `WindowFrame::toolbar(element, height)`: a
Johjoh-owned wrapper paints a transparent grain overlay, hosts the two
pictorial commands, and covers exactly one device pixel at the toolbar's
bottom edge with the active/inactive chrome boundary colour. The body painter
starts from that same colour. This matches the seam visually; it is **not** a
single texture shared with the native title/toolbar band. The toolbar artwork
itself still comes from Silvestris's painting underneath the overlay.

A future Silvestris improvement should expose an optional per-window unified
surface (mount one consumer painter beneath title, toolbar and content, and
suppress the chrome separator only for opting-in windows) and an optional
shallow selected appearance for pictorial toolbar buttons. Other Silvestris
consumers must keep the current appearance unless they opt in. That upstream
work is explicitly outside this Johjoh pass.