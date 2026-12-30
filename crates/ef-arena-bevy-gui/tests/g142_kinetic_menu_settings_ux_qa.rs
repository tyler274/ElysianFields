//! Regression QA tests for Wave G142.6 live kinetic menu and settings UX:
//! 1. Live zero-restart `reduced_motion` propagation from `LiveSettingsRes` to
//!    `ReducedMotion` and slanted `-6 deg` Persona 5 cutout callout cards.
//! 2. `LiveSettingsRes` 9-segment VRAM bar math and reserve parity matching
//!    `G141_VRAM_TABLE_PARITY.md` across all 5 hardware presets x 5 graphics presets.
//! 3. Live `KineticThemeStyle` switching and `1280x720` / `1440x900` viewport fit.
//! 4. `HubToggleReducedMotion` parity across `ReducedMotion`, `KineticForegroundState`,
//!    `DesktopModeHubResource`, and `OddsPersonaHudState`, plus `0 ms` transition skip.

#![forbid(unsafe_code)]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::ecs::message::Messages;
use bevy::prelude::QueryState;
use bevy_kinetic_ui::KineticThemeStyle;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, DesktopModeHubResource, G115UnifiedGuiState,
    KineticForegroundState, KineticModeCardMarker, KineticSpringControl, KineticStyleSelection,
    OddsPersonaHudResource, P5_CRIMSON, P5_SLANT_DEG, ReducedMotion, build_headless_arena_app,
    evaluate_kinetic_viewport_fit, p5_menu_palette,
};
use ef_live_settings::{
    GameSettingsV1, GraphicsPreset, HardwarePreset, HardwareProfile, LiveSettingsBevyPlugin,
    LiveSettingsRes, SettingsCommandEvent,
};

#[test]
fn live_settings_reduced_motion_propagates_to_kinetic_stage_and_snaps_slant() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.world_mut()
        .resource_mut::<KineticStyleSelection>()
        .set(KineticThemeStyle::PunkCutout);
    app.update();

    let slanted_before = {
        let world = app.world_mut();
        let mut q: QueryState<(&KineticModeCardMarker, &KineticSpringControl)> = world.query();
        q.iter(world)
            .filter(|(_, ctrl)| (ctrl.base_skew_deg - P5_SLANT_DEG).abs() < 1.0e-3)
            .count()
    };
    assert_eq!(slanted_before, 7);

    // Flip reduced_motion via LiveSettingsRes (zero restart).
    let mut rm_on = GameSettingsV1::from_preset(GraphicsPreset::High);
    rm_on.ux.reduced_motion = true;
    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::ApplyImmediate(Box::new(rm_on)));
    app.update();
    app.update();

    assert!(
        app.world()
            .resource::<G115UnifiedGuiState>()
            .last_reduced_motion
    );
    assert!(app.world().resource::<ReducedMotion>().enabled);
    assert!(
        app.world()
            .resource::<KineticForegroundState>()
            .reduced_motion
    );
    assert!(
        !app.world()
            .resource::<LiveSettingsRes>()
            .ui_model
            .requires_app_restart
    );

    {
        let world = app.world_mut();
        let mut q: QueryState<(&KineticModeCardMarker, &KineticSpringControl)> = world.query();
        for (_, ctrl) in q.iter(world) {
            assert_eq!(ctrl.base_skew_deg, 0.0);
        }
    }

    // Flip reduced_motion back off live and confirm slant restores with zero restarts.
    let mut rm_off = GameSettingsV1::from_preset(GraphicsPreset::High);
    rm_off.ux.reduced_motion = false;
    app.world_mut()
        .resource_mut::<Messages<SettingsCommandEvent>>()
        .write(SettingsCommandEvent::ApplyImmediate(Box::new(rm_off)));
    app.update();
    app.update();

    assert!(!app.world().resource::<ReducedMotion>().enabled);
    assert!(
        !app.world()
            .resource::<KineticForegroundState>()
            .reduced_motion
    );
    assert!(
        !app.world()
            .resource::<LiveSettingsRes>()
            .ui_model
            .requires_app_restart
    );

    let slanted_after = {
        let world = app.world_mut();
        let mut q: QueryState<(&KineticModeCardMarker, &KineticSpringControl)> = world.query();
        q.iter(world)
            .filter(|(_, ctrl)| (ctrl.base_skew_deg - P5_SLANT_DEG).abs() < 1.0e-3)
            .count()
    };
    assert_eq!(slanted_after, 7);
}

#[test]
fn live_settings_vram_bar_segments_sum_and_match_documented_budgets() {
    let expected_available = [
        (HardwarePreset::DesktopRtx4090_24Gb, 23_296_u64),
        (HardwarePreset::MidRange_8Gb, 7_296_u64),
        (HardwarePreset::Laptop_6Gb, 5_376_u64),
        (HardwarePreset::MobileSoc_4Gb, 3_072_u64),
        (HardwarePreset::IntegratedWebGpu_2Gb, 1_664_u64),
    ];

    let graphics_presets = [
        GraphicsPreset::Low,
        GraphicsPreset::Medium,
        GraphicsPreset::High,
        GraphicsPreset::Ultra,
        GraphicsPreset::Cinematic,
    ];

    for (hw_preset, expected_avail_mb) in expected_available {
        let hardware = HardwareProfile::from_preset(hw_preset);
        assert_eq!(hardware.available_budget_mb(), expected_avail_mb);

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(LiveSettingsBevyPlugin::new(
                GameSettingsV1::default(),
                hardware,
            ));

        for g_preset in graphics_presets {
            app.world_mut()
                .resource_mut::<Messages<SettingsCommandEvent>>()
                .write(SettingsCommandEvent::ApplyPreset(g_preset));
            app.update();

            let res = app.world().resource::<LiveSettingsRes>();
            let bar = &res.ui_model.vram_bar;
            assert_eq!(bar.segments.len(), 10);
            let seg_sum: u64 = bar.segments.iter().map(|s| s.mb).sum();
            assert_eq!(seg_sum, bar.total_mb);
            assert_eq!(bar.available_mb, expected_avail_mb);
            assert_eq!(
                bar.headroom_mb,
                (bar.available_mb as i64) - (bar.total_mb as i64)
            );
            assert!(bar.usage_ratio.is_finite() && bar.usage_ratio >= 0.0);
            for seg in &bar.segments {
                assert!(seg.fraction.is_finite() && (0.0..=1.0).contains(&seg.fraction));
            }
            assert!(!res.ui_model.requires_app_restart);
        }
    }
}

#[test]
fn zero_restart_kinetic_style_switch_and_viewport_fit_desktop_resolutions() {
    let punk = p5_menu_palette(KineticThemeStyle::PunkCutout);
    let serif = p5_menu_palette(KineticThemeStyle::PainterlySerif);
    let orbit = p5_menu_palette(KineticThemeStyle::StickerOrbit);
    assert_eq!(punk.accent, P5_CRIMSON);
    assert_ne!(punk.accent, serif.accent);
    assert_ne!(punk.accent, orbit.accent);

    let mut fg = KineticForegroundState::new(KineticThemeStyle::PunkCutout, false);
    assert_eq!(fg.cycle_style(), KineticThemeStyle::PainterlySerif);
    assert_eq!(fg.cycle_style(), KineticThemeStyle::StickerOrbit);
    assert_eq!(fg.cycle_style(), KineticThemeStyle::PunkCutout);
    assert_eq!(fg.style_switch_count, 3);

    for reduced in [false, true] {
        let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
        app.world_mut()
            .resource_mut::<KineticStyleSelection>()
            .set(KineticThemeStyle::PunkCutout);
        app.world_mut().resource_mut::<ReducedMotion>().enabled = reduced;
        app.update();

        let world = app.world_mut();
        let mut ctrl_q = world.query::<&KineticSpringControl>();
        let controls: Vec<&KineticSpringControl> = ctrl_q.iter(world).collect();
        let preset = KineticThemeStyle::PunkCutout.preset();

        for (w, h) in [(1280.0_f32, 720.0_f32), (1440.0_f32, 900.0_f32)] {
            let fit = evaluate_kinetic_viewport_fit(w, h, &preset, &controls);
            assert!(
                fit.is_ok(),
                "viewport fit failed at {w}x{h} (reduced={reduced}): {fit:?}"
            );
        }
    }
}

#[test]
fn hub_reduced_motion_toggle_syncs_odds_persona_and_skip_is_zero_ms() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    let mut fg = app.world().resource::<KineticForegroundState>().clone();
    fg.skip_transition();
    assert!((fg.wipe_progress - 1.0).abs() < 1.0e-5);
    assert!(fg.is_wipe_settled());

    // Invoke HubToggleReducedMotion button handler directly via UI action queue.
    let btn_ent = app
        .world_mut()
        .spawn((
            ArenaButtonAction::HubToggleReducedMotion,
            #[allow(deprecated)]
            bevy::ui::Interaction::Pressed,
        ))
        .id();
    app.update();
    app.world_mut().despawn(btn_ent);

    assert!(app.world().resource::<ReducedMotion>().enabled);
    assert!(
        app.world()
            .resource::<KineticForegroundState>()
            .reduced_motion
    );
    assert!(
        app.world()
            .resource::<DesktopModeHubResource>()
            .perf_hud
            .accessibility()
            .reduced_motion
    );
    assert!(
        app.world()
            .resource::<OddsPersonaHudResource>()
            .reduced_motion
    );
}
