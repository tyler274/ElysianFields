//! Headless smoke tests for `ef-bevy-web-app` configuration, safe-area insets,
//! Bevy `0.20.1` window descriptors, and `TouchInput` routing into `MobileTouchShell`.

use bevy::ecs::entity::Entity;
use bevy::ecs::message::Messages;
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::math::Vec2;
use bevy::window::WindowMode;
use ef_arena_bevy_gui::{ArenaBevyScreenState, ArenaGuiLaunchConfig, ArenaGuiSessionResource};
use ef_bevy_web_app::{
    BevyWebAppConfig, DEFAULT_CANVAS_SELECTOR, FramePacerMode, Handedness, LayoutBreakpoint,
    MobileShellResource, MobileTouchActionQueue, PlatformTarget, SafeAreaInsets,
    SafeAreaInsetsResource, ShellAction, ViewportMetrics, build_headless_web_app,
    configure_primary_window,
};
use ef_mobile_touch_shell::RecognizedGesture;

#[test]
fn browser_wasm_config_validates_canvas_and_solo_mode() {
    let valid = BevyWebAppConfig::browser_wasm_solo();
    assert_eq!(valid.platform, PlatformTarget::BrowserWasm);
    assert_eq!(valid.canvas_selector, DEFAULT_CANVAS_SELECTOR);
    assert_eq!(valid.canvas_element_id(), "bevy-canvas");
    assert!(valid.fit_canvas_to_parent);
    assert!(valid.validate().is_ok());

    let mut bad_selector = valid.clone();
    bad_selector.canvas_selector = "bevy-canvas".to_owned();
    assert!(bad_selector.validate().is_err());

    let mut bad_mode = valid.clone();
    bad_mode.arena_launch = ArenaGuiLaunchConfig::JoinPod {
        server_addr: "127.0.0.1:47700".to_owned(),
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
    };
    assert!(bad_mode.validate().is_err());

    let mut empty_title = valid;
    empty_title.title = "   ".to_owned();
    assert!(empty_title.validate().is_err());
}

#[test]
fn window_descriptors_match_platform_profiles() {
    let web_cfg = BevyWebAppConfig::browser_wasm_solo();
    let web_win = configure_primary_window(&web_cfg);
    assert_eq!(web_win.canvas.as_deref(), Some("#bevy-canvas"));
    assert!(web_win.fit_canvas_to_parent);
    assert!(web_win.prevent_default_event_handling);

    let mobile_cfg = BevyWebAppConfig::mobile_touch_default();
    let mobile_win = configure_primary_window(&mobile_cfg);
    assert!(matches!(
        mobile_win.mode,
        WindowMode::BorderlessFullscreen(_)
    ));
    assert!(!mobile_win.decorations);
    assert!(mobile_win.prevent_default_event_handling);

    let desktop_cfg = BevyWebAppConfig {
        platform: PlatformTarget::Desktop,
        ..Default::default()
    };
    let desktop_win = configure_primary_window(&desktop_cfg);
    assert!(desktop_win.canvas.is_none());
    assert!(matches!(desktop_win.mode, WindowMode::Windowed));
}

#[test]
fn safe_area_insets_resource_is_compatible_with_mobile_touch_shell() {
    let insets = SafeAreaInsets {
        top_px: 141,
        right_px: 0,
        bottom_px: 102,
        left_px: 0,
    };
    let resource = SafeAreaInsetsResource::new(insets);
    let viewport = resource.apply_to(ViewportMetrics::phone_portrait_default());
    assert_eq!(viewport.insets, insets);

    let mut shell = MobileShellResource::new(
        viewport,
        Handedness::RightHanded,
        FramePacerMode::Balanced60,
    )
    .expect("valid phone portrait viewport");
    assert_eq!(shell.breakpoint, LayoutBreakpoint::PhonePortrait);

    let updated = SafeAreaInsets {
        top_px: 48,
        right_px: 24,
        bottom_px: 36,
        left_px: 24,
    };
    shell.apply_safe_area(updated).expect("safe area update");
    assert_eq!(shell.shell.layout.viewport.insets, updated);
}

#[test]
fn headless_app_mounts_arena_gui_and_routes_touch_inputs() {
    let config = BevyWebAppConfig::mobile_touch_default();
    let mut app = build_headless_web_app(config).expect("headless app builds");

    app.update();

    assert!(app.world().contains_resource::<ArenaGuiSessionResource>());
    assert!(app.world().contains_resource::<SafeAreaInsetsResource>());
    assert!(app.world().contains_resource::<MobileShellResource>());
    assert!(
        app.world()
            .get_resource::<bevy::state::state::State<ArenaBevyScreenState>>()
            .is_some()
    );

    let tap_pos = Vec2::new(400.0, 220.0);
    app.world_mut()
        .resource_mut::<Messages<TouchInput>>()
        .write(TouchInput {
            phase: TouchPhase::Started,
            position: tap_pos,
            window: Entity::PLACEHOLDER,
            force: None,
            id: 1,
        });
    app.update();

    app.world_mut()
        .resource_mut::<Messages<TouchInput>>()
        .write(TouchInput {
            phase: TouchPhase::Ended,
            position: tap_pos,
            window: Entity::PLACEHOLDER,
            force: None,
            id: 1,
        });
    app.update();

    let routed = app
        .world()
        .resource::<MobileShellResource>()
        .touch_events_routed;
    assert_eq!(routed, 2);

    let actions = app
        .world_mut()
        .resource_mut::<MobileTouchActionQueue>()
        .drain_all();
    assert!(
        actions.iter().any(|action| matches!(
            action,
            ShellAction::Gesture(RecognizedGesture::TapInspect { .. })
        )),
        "expected TapInspect gesture from tap sequence, got: {actions:?}"
    );
}

#[cfg(feature = "tabletop-3d")]
#[test]
fn web_tabletop_3d_plugin_enforces_aces_and_transparent_live_hud() {
    use bevy::app::App;
    use bevy::camera::{Camera, Camera2d, ClearColorConfig};
    use bevy::color::Color;
    use bevy::core_pipeline::tonemapping::Tonemapping;
    use bevy::ecs::query::With;
    use bevy::state::app::{AppExtStates, StatesPlugin};
    use bevy::ui::BackgroundColor;
    use ef_arena_bevy_gui::ArenaUiRoot;
    use ef_bevy_table_3d::{CommanderCameraRig, Tabletop3dCamera};
    use ef_bevy_web_app::{WebTabletop3dPlugin, WebTabletop3dSyncIndex};

    let mut app = App::new();
    app.add_plugins((bevy::MinimalPlugins, StatesPlugin, WebTabletop3dPlugin));
    let cam3d = app
        .world_mut()
        .spawn((Tabletop3dCamera, Tonemapping::TonyMcMapface))
        .id();
    let root = app
        .world_mut()
        .spawn((ArenaUiRoot, BackgroundColor(Color::srgb(0.05, 0.07, 0.10))))
        .id();
    app.insert_state(ArenaBevyScreenState::LiveTabletop);

    app.update();

    assert_eq!(
        app.world().entity(cam3d).get::<Tonemapping>(),
        Some(&Tonemapping::AcesFitted)
    );
    assert_eq!(
        app.world().entity(root).get::<BackgroundColor>(),
        Some(&BackgroundColor(Color::NONE))
    );
    let mut cam2d_query = app.world_mut().query_filtered::<&Camera, With<Camera2d>>();
    let overlay_cam = cam2d_query
        .iter(app.world())
        .next()
        .expect("Camera2d UI overlay spawned");
    assert_eq!(overlay_cam.order, 1);
    assert!(matches!(overlay_cam.clear_color, ClearColorConfig::None));
    assert_eq!(
        app.world().resource::<CommanderCameraRig>().target_eye,
        [0.0, 9.8, 12.6]
    );
    assert!(
        !app.world()
            .resource::<WebTabletop3dSyncIndex>()
            .entities_by_object
            .is_empty(),
        "showcase slabs should populate initial 3D tabletop"
    );
}

#[test]
fn dpr_clamping_and_responsive_canvas_resize_are_bounded() {
    use ef_bevy_web_app::{
        DEFAULT_MAX_DPR_BPS, MAX_CANVAS_HEIGHT, MAX_CANVAS_WIDTH, MIN_CANVAS_HEIGHT,
        MIN_CANVAS_WIDTH, clamp_dpr_bps, clamp_dpr_scale_factor, compute_responsive_canvas_size,
    };

    assert_eq!(clamp_dpr_bps(5_000, DEFAULT_MAX_DPR_BPS), 10_000);
    assert_eq!(clamp_dpr_bps(15_000, DEFAULT_MAX_DPR_BPS), 15_000);
    assert_eq!(clamp_dpr_bps(30_000, DEFAULT_MAX_DPR_BPS), 20_000);

    assert_eq!(clamp_dpr_scale_factor(f32::NAN, DEFAULT_MAX_DPR_BPS), 1.0);
    assert_eq!(
        clamp_dpr_scale_factor(f32::INFINITY, DEFAULT_MAX_DPR_BPS),
        1.0
    );
    assert_eq!(clamp_dpr_scale_factor(0.0, DEFAULT_MAX_DPR_BPS), 1.0);
    assert_eq!(clamp_dpr_scale_factor(3.5, DEFAULT_MAX_DPR_BPS), 2.0);

    let tiny = compute_responsive_canvas_size(0, 0, 10_000, DEFAULT_MAX_DPR_BPS);
    assert_eq!(tiny.logical_width_px, MIN_CANVAS_WIDTH);
    assert_eq!(tiny.logical_height_px, MIN_CANVAS_HEIGHT);

    let huge = compute_responsive_canvas_size(3_840, 2_160, 30_000, DEFAULT_MAX_DPR_BPS);
    assert!(huge.backing_width_px <= MAX_CANVAS_WIDTH);
    assert!(huge.backing_height_px <= MAX_CANVAS_HEIGHT);
    assert_eq!(huge.dpr_bps, 10_000);

    let laptop = compute_responsive_canvas_size(1_280, 720, 20_000, DEFAULT_MAX_DPR_BPS);
    assert_eq!(laptop.backing_width_px, 2_560);
    assert_eq!(laptop.backing_height_px, 1_440);
    assert_eq!(laptop.dpr_bps, 20_000);
}

#[test]
fn backend_safety_profiles_and_ascii_labels_are_enforced() {
    use ef_bevy_web_app::{
        DEFAULT_WINDOW_TITLE, WebRenderBackend, assert_ascii_hud_label, sanitize_ascii_hud_label,
    };

    let gl2 = WebRenderBackend::WebGl2.safety_profile();
    assert!(gl2.requires_aces_fitted_tonemapping);
    assert!(!gl2.allows_storage_textures);
    assert!(gl2.max_texture_dimension_2d <= 4096);

    let gpu = WebRenderBackend::WebGpu.safety_profile();
    assert!(gpu.requires_aces_fitted_tonemapping);
    assert!(gpu.allows_storage_textures);
    assert!(gpu.max_texture_dimension_2d <= 8192);

    assert!(assert_ascii_hud_label(DEFAULT_WINDOW_TITLE).is_ok());
    for label in [
        PlatformTarget::BrowserWasm.hud_label(),
        PlatformTarget::MobileTouch.hud_label(),
        PlatformTarget::Desktop.hud_label(),
        WebRenderBackend::WebGl2.hud_label(),
        WebRenderBackend::WebGpu.hud_label(),
        WebRenderBackend::Headless.hud_label(),
    ] {
        assert!(assert_ascii_hud_label(label).is_ok());
    }
    assert!(assert_ascii_hud_label("Bad \u{2014} Label").is_err());
    assert_eq!(
        sanitize_ascii_hud_label("Bad \u{2014} Label"),
        "Bad - Label"
    );

    let mut bad_dpr = BevyWebAppConfig::browser_wasm_solo();
    bad_dpr.max_dpr_bps = 5_000;
    assert!(bad_dpr.validate().is_err());
}

#[test]
fn mobile_shell_resource_syncs_responsive_resize_and_camera_zoom() {
    use ef_bevy_web_app::DEFAULT_MAX_DPR_BPS;

    let insets = SafeAreaInsets {
        top_px: 40,
        right_px: 20,
        bottom_px: 30,
        left_px: 20,
    };
    let mut shell = MobileShellResource::new(
        ViewportMetrics::phone_landscape_default(),
        Handedness::RightHanded,
        FramePacerMode::Balanced60,
    )
    .expect("valid shell");
    shell.apply_safe_area(insets).expect("apply safe area");
    shell
        .sync_responsive_viewport_size(1_280, 720, 30_000, DEFAULT_MAX_DPR_BPS)
        .expect("responsive resize");
    assert_eq!(shell.shell.layout.viewport.width_px, 2_560);
    assert_eq!(shell.shell.layout.viewport.height_px, 1_440);
    assert_eq!(shell.shell.layout.viewport.dpi_scale_bps, 20_000);
    assert_eq!(shell.shell.layout.viewport.insets, insets);

    shell.camera.set_target_zoom_bps(18_000);
    shell.camera.step_towards_target(5_000);
    assert!(shell.camera.current_zoom_bps > 10_000);
    shell.reset_camera();
    assert_eq!(shell.camera.current_zoom_bps, 10_000);
}
