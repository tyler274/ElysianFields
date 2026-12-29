//! Headless Bevy `0.20.1` integration tests for `G127Dlss5NeuralGuiBridgePlugin`.

use bevy::MinimalPlugins;
use bevy::app::App;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, DLSS5_ALL_SEMANTIC_CLASSES_MASK, DLSS5_BASE_NEURAL_VRAM_MIB,
    DLSS5_MAX_STYLE_LOCK_BPS, DLSS5_PER_CLASS_VRAM_MIB, DLSS5_REDUCED_MOTION_FLICKER_CAP_BPS,
    Dlss5NeuralBackendMode, G115UnifiedGuiState, G127Dlss5NeuralGuiBridgePlugin,
    G127Dlss5NeuralGuiState, UpdateDlss5NeuralGuiSettings, build_headless_arena_app,
};

#[test]
fn arena_bevy_gui_mounts_dlss5_bridge_idempotently_and_mirrors_reduced_motion() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    assert!(app.is_plugin_added::<G127Dlss5NeuralGuiBridgePlugin>());

    app.world_mut()
        .resource_mut::<G115UnifiedGuiState>()
        .last_reduced_motion = true;
    app.update();

    let state = app.world().resource::<G127Dlss5NeuralGuiState>();
    assert!(state.reduced_motion);
    assert!(!state.spatial_radius_halving_allowed);
    assert_eq!(state.restarts_required, 0);
    assert_eq!(
        state.active_backend,
        Dlss5NeuralBackendMode::FallbackPbrWebGpu
    );
    assert!(state.temporal_flicker_sensitivity_bps <= DLSS5_REDUCED_MOTION_FLICKER_CAP_BPS);
    assert_eq!(
        state.semantic_classes_enabled_mask,
        DLSS5_ALL_SEMANTIC_CLASSES_MASK
    );
    assert!(state.tick_count >= 1);
    assert_ne!(state.snapshot_digest, 0);
}

#[test]
fn live_message_updates_style_lock_vram_delta_and_rejects_spatial_halving() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, G127Dlss5NeuralGuiBridgePlugin));

    app.world_mut().write_message(UpdateDlss5NeuralGuiSettings {
        native_neural_pt_enabled: Some(true),
        native_runtime_available: Some(true),
        artist_style_lock_bps: Some(15_000),
        semantic_classes_enabled_mask: Some(0b0000_1111),
        requested_spatial_radius_halving: Some(true),
        temporal_flicker_sensitivity_bps: Some(9_000),
    });
    app.update();

    let state = app.world().resource::<G127Dlss5NeuralGuiState>();
    assert_eq!(state.active_backend, Dlss5NeuralBackendMode::NativeNeuralPt);
    assert_eq!(state.artist_style_lock_bps, DLSS5_MAX_STYLE_LOCK_BPS);
    assert_eq!(state.semantic_classes_enabled_mask, 0b0000_1111);
    assert!(!state.spatial_radius_halving_allowed);
    assert_eq!(state.halving_rejections, 1);
    assert_eq!(state.restarts_required, 0);
    let expected_vram = DLSS5_BASE_NEURAL_VRAM_MIB + 4 * DLSS5_PER_CLASS_VRAM_MIB;
    assert_eq!(state.estimated_vram_mib, expected_vram);
    assert_eq!(state.vram_delta_mib, expected_vram as i32);

    // Disabling native neural PT falls back cleanly with zero VRAM overhead and zero restarts.
    app.world_mut().write_message(UpdateDlss5NeuralGuiSettings {
        native_neural_pt_enabled: Some(false),
        ..UpdateDlss5NeuralGuiSettings::default()
    });
    app.update();

    let state = app.world().resource::<G127Dlss5NeuralGuiState>();
    assert_eq!(
        state.active_backend,
        Dlss5NeuralBackendMode::FallbackPbrWebGpu
    );
    assert_eq!(state.estimated_vram_mib, 0);
    assert_eq!(state.vram_delta_mib, 0);
    assert_eq!(state.restarts_required, 0);
}

#[test]
fn dlss5_gui_snapshot_digest_is_deterministic_across_fresh_apps() {
    let msg = UpdateDlss5NeuralGuiSettings {
        native_neural_pt_enabled: Some(true),
        native_runtime_available: Some(true),
        artist_style_lock_bps: Some(8_250),
        semantic_classes_enabled_mask: Some(0b1101_0111),
        requested_spatial_radius_halving: Some(false),
        temporal_flicker_sensitivity_bps: Some(4_500),
    };

    let mut app_a = App::new();
    app_a.add_plugins((MinimalPlugins, G127Dlss5NeuralGuiBridgePlugin));
    app_a.world_mut().write_message(msg);
    app_a.update();

    let mut app_b = App::new();
    app_b.add_plugins((MinimalPlugins, G127Dlss5NeuralGuiBridgePlugin));
    app_b.world_mut().write_message(msg);
    app_b.update();

    let digest_a = app_a
        .world()
        .resource::<G127Dlss5NeuralGuiState>()
        .snapshot_digest;
    let digest_b = app_b
        .world()
        .resource::<G127Dlss5NeuralGuiState>()
        .snapshot_digest;
    assert_eq!(digest_a, digest_b);
    assert_ne!(digest_a, 0);
}
