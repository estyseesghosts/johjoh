//! Johjoh desktop app: one fixed Aqua-Light utility window.
//!
//! Initialization and window creation live here. State and actions are in
//! `app`, toolbar commands in `commands`, the two pages in `views`, app-owned
//! drawings in `artwork`, ROM-icon conversion in `image`, and off-thread jobs
//! in `worker`. johjoh-core owns validation and every filesystem change.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod artwork;
mod commands;
mod image;
mod views;
mod worker;

use gpui::{px, size, App, AppContext, Bounds};
use silvestris::{ThemeId, ThemePreference};

use crate::app::Johjoh;

gpui::actions!(johjoh, [FocusNext, FocusPrevious]);

const CONTEXT: &str = "Johjoh";
/// Fixed utility window, in logical pixels (docs/20).
const WINDOW_W: f32 = 800.;
const WINDOW_H: f32 = 480.;

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        // Aqua Light only: no Geist, no dark mode, no theme switcher.
        if let Err(error) = silvestris::init(ThemePreference::explicit(ThemeId::AQUA_LIGHT), cx) {
            eprintln!("{error:#}");
            cx.quit();
            return;
        }
        // Keep Tab/Shift-Tab and Space working with command-backed controls.
        cx.bind_keys([
            gpui::KeyBinding::new("tab", FocusNext, Some(CONTEXT)),
            gpui::KeyBinding::new("shift-tab", FocusPrevious, Some(CONTEXT)),
        ]);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(WINDOW_W), px(WINDOW_H)), cx);
        let options = silvestris::chrome::fixed_window_options("johjoh", bounds, cx);
        if let Err(error) = silvestris::chrome::open_window(options, cx, |window, cx| {
            let root = cx.new(|cx| Johjoh::new(window, cx));
            root.update(cx, |this, cx| this.register_commands(cx));
            root
        }) {
            eprintln!("cannot open the window: {error:#}");
            cx.quit();
            return;
        }
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use gpui::Bounds;
    use silvestris::test_support::scenario::Scenario;

    use crate::app::{Johjoh, Page};
    use crate::artwork::layout;

    fn open() -> Scenario {
        let mut scenario = Scenario::new();
        scenario.open(Johjoh::new);
        scenario.update(|window, cx| {
            window
                .root::<Johjoh>()
                .flatten()
                .expect("root view")
                .update(cx, |this, cx| this.register_commands(cx));
        });
        scenario.draw();
        scenario
    }

    fn read<R>(scenario: &mut Scenario, f: impl FnOnce(&Johjoh) -> R) -> R {
        scenario.update(|window, cx| {
            let root = window.root::<Johjoh>().flatten().expect("root view");
            f(root.read(cx))
        })
    }

    fn set_page(scenario: &mut Scenario, page: Page) {
        scenario.update(|window, cx| {
            window
                .root::<Johjoh>()
                .flatten()
                .expect("root view")
                .update(cx, |this, cx| this.set_page(page, cx));
        });
        scenario.draw();
    }

    fn box_of(scenario: &mut Scenario, selector: &'static str) -> (f32, f32, f32, f32) {
        let b: Bounds<gpui::Pixels> = scenario.bounds(selector);
        (
            f32::from(b.origin.x),
            f32::from(b.origin.y),
            f32::from(b.size.width),
            f32::from(b.size.height),
        )
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 2.
    }

    #[test]
    fn install_is_the_default_page_and_install_is_disabled_without_inputs() {
        let mut scenario = open();
        let (page, blocker) = read(&mut scenario, |s| (s.page, s.blocker().map(str::to_string)));
        assert_eq!(page, Page::Install);
        assert_eq!(blocker.as_deref(), Some("Add a game."));
    }

    #[test]
    fn log_is_reachable_and_the_selected_page_is_idempotent() {
        let mut scenario = open();
        set_page(&mut scenario, Page::Log);
        assert_eq!(read(&mut scenario, |s| s.page), Page::Log);
        // Selecting the already selected page is a no-op.
        set_page(&mut scenario, Page::Log);
        assert_eq!(read(&mut scenario, |s| s.page), Page::Log);
        set_page(&mut scenario, Page::Install);
        assert_eq!(read(&mut scenario, |s| s.page), Page::Install);
    }

    #[test]
    fn a_missing_rom_and_destination_block_install() {
        let mut scenario = open();
        let (blocker, verified, has_dest) = read(&mut scenario, |s| {
            (
                s.blocker().map(str::to_string),
                s.verified().count(),
                s.destination.is_some(),
            )
        });
        assert_eq!(blocker.as_deref(), Some("Add a game."));
        assert_eq!(verified, 0);
        assert!(!has_dest);
    }

    #[test]
    fn dropping_more_than_three_roms_cannot_start_more_three_checks() {
        let mut scenario = open();
        scenario.update(|window, cx| {
            window
                .root::<Johjoh>()
                .flatten()
                .expect("root view")
                .update(cx, |this, cx| {
                    let paths: Vec<std::path::PathBuf> = (0..6)
                        .map(|i| std::path::PathBuf::from(format!("game-{i}.nds")))
                        .collect();
                    this.add_roms(paths, cx);
                });
        });
        assert_eq!(read(&mut scenario, |s| s.roms.len()), 3);
    }

    #[test]
    fn the_appliance_body_has_one_status_strip_and_no_log_pane() {
        let mut scenario = open();
        scenario.draw();
        let (_, _, _, height) = box_of(&mut scenario, "status-strip");
        assert!(near(height, layout::STATUS_H));
        assert!(scenario.try_bounds("sd-card").is_some());
        assert!(scenario.try_bounds("scale-row").is_some());
        assert!(scenario.try_bounds("transfer-channel").is_some());
        assert!(scenario.try_bounds("install").is_some());
        assert!(scenario.try_bounds("device-row").is_some());
        assert!(scenario.try_bounds("cartridge-rack").is_some());
        assert!(scenario.try_bounds("transfer-channel").is_some());
        assert!(scenario.try_bounds("scale-row").is_some());
        assert!(scenario.try_bounds("log-page").is_none());
    }

    #[test]
    fn the_fixed_status_baseline_survives_every_supported_display_scale() {
        let mut scenario = open();
        for factor in [1.0, 1.25, 1.5, 2.0] {
            let window = scenario.active_window();
            scenario
                .app()
                .simulate_window_scale_factor_change(window, factor);
            scenario.draw();
            let (_, _, _, height) = box_of(&mut scenario, "status-strip");
            assert!(
                near(height, layout::STATUS_H),
                "status baseline moved at {factor}x"
            );
        }
    }

    /// Stable geometry is the point of the appliance: no drift at any DPI.
    #[test]
    fn the_locked_appliance_geometry_survives_every_supported_display_scale() {
        let mut scenario = open();
        for factor in [1.0, 1.25, 1.5, 2.0] {
            let window = scenario.active_window();
            scenario
                .app()
                .simulate_window_scale_factor_change(window, factor);
            scenario.draw();
            let (_, _, row_w, _) = box_of(&mut scenario, "device-row");
            let (rack_x, _, rack_w, rack_h) = box_of(&mut scenario, "cartridge-rack");
            let (channel_x, _, channel_w, _) = box_of(&mut scenario, "transfer-channel");
            let (sd_x, _, sd_w, _) = box_of(&mut scenario, "sd-card");
            let (_, scale_y, _, scale_h) = box_of(&mut scenario, "scale-row");
            let (_, status_y, _, status_h) = box_of(&mut scenario, "status-strip");

            assert!(near(row_w, layout::CONTENT_W), "row width at {factor}x");
            assert!(near(rack_w, layout::RACK_W), "rack width at {factor}x");
            assert!(near(rack_h, layout::RACK_H), "rack height at {factor}x");
            assert!(
                near(channel_w, layout::CONNECTOR_W),
                "groove width at {factor}x"
            );
            assert!(near(sd_w, layout::SD_W), "SD width at {factor}x");
            assert!(near(scale_h, layout::SCALE_H), "scale height at {factor}x");
            assert!(
                near(status_h, layout::STATUS_H),
                "status height at {factor}x"
            );

            // Source → groove → destination, with no overlap, in stable slots.
            assert!(
                rack_x + rack_w <= channel_x,
                "rack overlaps groove at {factor}x"
            );
            assert!(
                channel_x + channel_w <= sd_x,
                "groove overlaps SD at {factor}x"
            );
            assert!(
                scale_y + scale_h <= status_y,
                "status is not below scaling at {factor}x"
            );
        }
    }

    #[test]
    fn rom_picker_is_native_multi_file_only() {
        let mut scenario = open();
        scenario.update(|window, cx| {
            window
                .root::<Johjoh>()
                .flatten()
                .expect("root view")
                .update(cx, |this, cx| this.browse_roms(window, cx));
        });
        assert!(scenario.app().did_prompt_for_paths());

        scenario.app().simulate_path_prompt_response(|options| {
            assert!(options.files);
            assert!(!options.directories);
            assert!(options.multiple);
            assert_eq!(options.prompt.as_deref(), Some("Choose Game ROMs"));
            // No native extension filter exists: `.nds` must be enforced by
            // add_roms(), which is the only validation path.
            Some(vec![
                PathBuf::from("heartgold.nds"),
                PathBuf::from("soulsilver.nds"),
                PathBuf::from("notes.txt"),
            ])
        });
        scenario.app().run_until_parked();
        scenario.draw();

        let names = read(&mut scenario, |s| {
            s.roms
                .iter()
                .map(|r| r.path.file_name().unwrap().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        });
        assert_eq!(names.len(), 2, "the non-.nds selection must be rejected");
        assert!(names.iter().any(|n| n == "heartgold.nds"));
        assert!(names.iter().any(|n| n == "soulsilver.nds"));
        assert!(!names.iter().any(|n| n == "notes.txt"));
    }

    #[test]
    fn destination_picker_is_native_single_directory() {
        let mut scenario = open();
        scenario.update(|window, cx| {
            window
                .root::<Johjoh>()
                .flatten()
                .expect("root view")
                .update(cx, |this, cx| this.browse_destination(window, cx));
        });
        assert!(scenario.app().did_prompt_for_paths());

        scenario.app().simulate_path_prompt_response(|options| {
            assert!(!options.files);
            assert!(options.directories);
            assert!(!options.multiple);
            assert_eq!(options.prompt.as_deref(), Some("Choose SD Card or Folder"));
            Some(vec![PathBuf::from(r"E:\sd\johjoh-test")])
        });
        scenario.app().run_until_parked();
        scenario.draw();

        assert_eq!(
            read(&mut scenario, |s| s.destination.clone()),
            Some(PathBuf::from(r"E:\sd\johjoh-test"))
        );
    }

    #[test]
    fn save_log_uses_the_native_save_dialog_and_cancellation_is_safe() {
        let mut scenario = open();
        scenario.update(|window, cx| {
            window
                .root::<Johjoh>()
                .flatten()
                .expect("root view")
                .update(cx, |this, cx| {
                    this.set_destination(PathBuf::from("johjoh-test"), cx);
                    this.save_log(window, cx);
                });
        });
        assert!(scenario.app().did_prompt_for_new_path());
        scenario.app().simulate_new_path_selection(|_| None);
        scenario.app().run_until_parked();
        scenario.draw();

        let (log, page) = read(&mut scenario, |s| {
            (s.log.iter().cloned().collect::<Vec<_>>(), s.page)
        });
        assert!(log.iter().any(|line| line == "Destination: johjoh-test"));
        assert!(!log.iter().any(|line| line.contains("Couldn’t")));
        assert_eq!(page, Page::Install);
    }

    #[test]
    fn the_whole_appliance_is_vertically_centered_not_top_pinned() {
        let mut scenario = open();
        let (_, row_y, _, row_h) = box_of(&mut scenario, "device-row");
        let (_, _, _, scale_h) = box_of(&mut scenario, "scale-row");
        let (_, status_y, _, status_h) = box_of(&mut scenario, "status-strip");
        let (_, page_y, _, page_h) = box_of(&mut scenario, "install-page");
        let top = row_y - page_y;
        let bottom = page_y + page_h - (status_y + status_h);
        assert!(top > 8., "the device row is pinned to the top: {top}");
        assert!(
            bottom > 8.,
            "the status strip is pinned to the bottom: {bottom}"
        );
        assert!(
            (top - bottom).abs() < 40.,
            "composition is not centered: {top} vs {bottom}"
        );
        assert!(
            status_y >= row_y + row_h + scale_h,
            "scale/status must not overlap"
        );
    }

    #[test]
    fn an_empty_selection_has_no_dead_scale_control_and_keeps_the_default() {
        let mut scenario = open();
        let availability = read(&mut scenario, |s| s.scale_availability());
        assert!(!availability.enabled);
        assert_eq!(
            availability.presentation,
            crate::app::ScalePresentation::NoGames
        );
        assert!(scenario.try_bounds("scale-row").is_some());
        assert!(
            scenario.try_bounds("field-scale").is_none(),
            "no apparently broken selector"
        );
        scenario.update(|window, cx| {
            window
                .root::<Johjoh>()
                .flatten()
                .expect("root view")
                .update(cx, |this, cx| {
                    this.set_field_scale(johjoh_core::FieldScaleChoice::SharpWide, cx);
                });
        });
        assert_eq!(
            read(&mut scenario, |s| s.field_scale),
            johjoh_core::FieldScaleChoice::Original125
        );
    }

    #[test]
    fn changing_the_destination_preserves_roms_and_field_scale() {
        let mut scenario = open();
        scenario.update(|window, cx| {
            window
                .root::<Johjoh>()
                .flatten()
                .expect("root view")
                .update(cx, |this, cx| {
                    this.add_roms(vec![PathBuf::from("heartgold.nds")], cx);
                    this.field_scale = johjoh_core::FieldScaleChoice::SharpLarge;
                    this.set_destination(PathBuf::from(r"E:\long\destination\johjoh-test"), cx);
                });
        });
        let (count, scale, path, log) = read(&mut scenario, |s| {
            (
                s.roms.len(),
                s.field_scale,
                s.destination.clone(),
                s.log.iter().cloned().collect::<Vec<_>>(),
            )
        });
        assert_eq!(count, 1);
        assert_eq!(scale, johjoh_core::FieldScaleChoice::SharpLarge);
        assert_eq!(
            path.as_deref(),
            Some(std::path::Path::new(r"E:\long\destination\johjoh-test"))
        );
        assert!(
            log.iter()
                .any(|line| line.contains(r"E:\long\destination\johjoh-test")),
            "full path must live in Log"
        );
    }

    // ---- Source-level regressions for the two implementation mistakes -----

    /// The body of a free function, from its signature to its matching brace.
    fn function_body<'a>(source: &'a str, signature: &str) -> &'a str {
        let start = source
            .find(signature)
            .unwrap_or_else(|| panic!("no {signature}"));
        let open = source[start..].find('{').unwrap() + start;
        let mut depth = 0usize;
        for (offset, c) in source[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return &source[open..open + offset + 1];
                    }
                }
                _ => {}
            }
        }
        panic!("unbalanced body for {signature}");
    }

    #[test]
    fn the_transfer_arrow_has_no_progress_indicator_or_second_progress_bar() {
        let artwork = include_str!("artwork/mod.rs");
        let install = include_str!("views/install.rs");
        let connector = function_body(artwork, "pub fn connector(");
        assert!(
            !connector.contains("ProgressIndicator"),
            "the groove is not a progress control"
        );
        assert!(
            !connector.contains("progress"),
            "the groove has no progress input"
        );
        assert!(!artwork.contains("channel-progress"));
        assert!(!install.contains("channel-progress"));
        assert_eq!(
            install.matches("app.progress(").count(),
            1,
            "only the status strip may call progress()"
        );
        assert!(install.contains("status-progress"));
    }

    #[test]
    fn transparent_assets_are_dimmed_by_image_alpha_not_rectangles() {
        let artwork = include_str!("artwork/mod.rs");
        for signature in [
            "pub fn cartridge(",
            "pub fn empty_cartridge(",
            "pub fn sd_card(",
        ] {
            let body = function_body(artwork, signature);
            assert!(
                !body.contains(".bg("),
                "{signature} paints a rectangular overlay"
            );
            assert!(
                body.contains(".opacity("),
                "{signature} must dim the image itself"
            );
        }
    }

    #[test]
    fn the_shared_material_and_unboxed_action_area_are_enforced_in_source() {
        let app = include_str!("app.rs");
        let install = include_str!("views/install.rs");
        let log = include_str!("views/log.rs");
        let artwork = include_str!("artwork/mod.rs");
        let metal = include_str!("artwork/metal.rs");

        assert!(
            app.contains("BrushedMetalSurface::body(window, cx)"),
            "one body surface"
        );
        assert!(
            app.contains(".toolbar("),
            "the local toolbar wrapper must be mounted"
        );
        assert!(
            !app.contains("toolbar_component"),
            "no unmodified pictorial toolbar"
        );
        assert!(
            !install.contains("BrushedMetalSurface"),
            "Install must not paint a background"
        );
        assert!(
            !log.contains("BrushedMetalSurface"),
            "Log must not paint a second background"
        );
        assert!(
            !metal.contains("recessed_plate"),
            "the boxed tray painter must be deleted"
        );
        assert!(
            !install.contains("recessed_plate"),
            "the rack is invisible geometry"
        );

        let status = function_body(artwork, "pub fn status_display(");
        assert!(!status.contains("linear_gradient"), "no charcoal gradient");
        assert!(!status.contains("border_1"), "no boxed status border");
        assert!(!status.contains("rounded_full"), "no status lamp");
        assert!(!artwork.contains("pub enum Lamp"), "the lamp is gone");
        assert!(
            install.contains("default_button(!blocked)"),
            "default breathing when enabled"
        );
    }

    #[test]
    fn toolbar_and_completion_state_stay_single_sourced() {
        let commands = include_str!("commands.rs");
        let app = include_str!("app.rs");
        let install = include_str!("views/install.rs");
        let icons = include_str!("artwork/icons.rs");

        assert!(
            commands.contains("CommandRegistry::invoke"),
            "custom view dispatches real commands"
        );
        assert!(
            commands.contains("toolbar_surface"),
            "local pictorial presentation"
        );
        assert!(
            !commands.contains("ToolbarIconButton::new"),
            "no dark selected bevel"
        );
        assert!(
            icons.contains("NDS_CART_SVG") && icons.contains("CONSOLE_PNG"),
            "canonical artwork only"
        );
        assert!(
            app.contains("self.set_page(Page::Install, cx)"),
            "completion republishes toolbar state"
        );
        assert!(
            !app.contains("self.page = Page::Install"),
            "no silent page assignment"
        );
        assert!(
            install.contains("ScalePresentation::SinjohOnly"),
            "static Sinjoh statement"
        );
        assert!(!app.contains("Sinjoh scaling isn't available yet."));
        assert!(!install.contains("Sinjoh scaling isn't available yet."));
    }
}
