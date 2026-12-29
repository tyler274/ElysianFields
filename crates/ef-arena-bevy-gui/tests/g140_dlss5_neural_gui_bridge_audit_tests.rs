#![forbid(unsafe_code)]

use ef_arena_bevy_gui::{
    DLSS5_ALL_SEMANTIC_CLASSES_MASK, DLSS5_BASE_NEURAL_VRAM_MIB, DLSS5_DEFAULT_STYLE_LOCK_BPS,
    DLSS5_MAX_STYLE_LOCK_BPS, DLSS5_PER_CLASS_VRAM_MIB, DLSS5_REDUCED_MOTION_FLICKER_CAP_BPS,
    Dlss5NeuralBackendMode, G127Dlss5NeuralGuiState, UpdateDlss5NeuralGuiSettings,
    compute_neural_vram_mib,
};

#[test]
fn slider_vram_budget_and_style_lock_invariants_hold_at_extremes() {
    let mut state = G127Dlss5NeuralGuiState::default();
    assert_eq!(state.artist_style_lock_bps, DLSS5_DEFAULT_STYLE_LOCK_BPS);
    assert_eq!(
        state.active_backend,
        Dlss5NeuralBackendMode::FallbackPbrWebGpu
    );
    assert!(!state.spatial_radius_halving_allowed);
    assert_eq!(state.estimated_vram_mib, 0);
    assert_eq!(state.vram_delta_mib, 0);
    assert_eq!(state.restarts_required, 0);

    // Extreme u16 values clamp cleanly to [0, 10_000] bps and reject spatial halving.
    state.apply_update(UpdateDlss5NeuralGuiSettings {
        native_neural_pt_enabled: Some(true),
        native_runtime_available: Some(true),
        artist_style_lock_bps: Some(u16::MAX),
        semantic_classes_enabled_mask: Some(DLSS5_ALL_SEMANTIC_CLASSES_MASK),
        requested_spatial_radius_halving: Some(true),
        temporal_flicker_sensitivity_bps: Some(u16::MAX),
    });
    assert_eq!(state.artist_style_lock_bps, DLSS5_MAX_STYLE_LOCK_BPS);
    assert_eq!(
        state.temporal_flicker_sensitivity_bps,
        DLSS5_MAX_STYLE_LOCK_BPS
    );
    assert!(!state.spatial_radius_halving_allowed);
    assert_eq!(state.halving_rejections, 1);
    assert_eq!(
        state.estimated_vram_mib,
        DLSS5_BASE_NEURAL_VRAM_MIB + 8 * DLSS5_PER_CLASS_VRAM_MIB
    );
    assert_eq!(state.restarts_required, 0);

    // Enabling reduced_motion clamps temporal flicker down to 3_500 bps.
    state.reduced_motion = true;
    state.enforce_invariants_and_vram();
    assert_eq!(
        state.temporal_flicker_sensitivity_bps,
        DLSS5_REDUCED_MOTION_FLICKER_CAP_BPS
    );

    // Direct tampering with baseline_vram_mib stays overflow-safe via saturating subtraction.
    state.baseline_vram_mib = u32::MAX;
    state.enforce_invariants_and_vram();
    assert!(state.vram_delta_mib <= 0);
}

#[test]
fn unavailable_or_disabled_backend_always_falls_back_cleanly() {
    let mut state = G127Dlss5NeuralGuiState::default();

    // Host reports native runtime unavailable -> stays honestly on FallbackPbrWebGpu.
    state.apply_update(UpdateDlss5NeuralGuiSettings {
        native_neural_pt_enabled: Some(true),
        native_runtime_available: Some(false),
        ..UpdateDlss5NeuralGuiSettings::default()
    });
    assert_eq!(
        state.active_backend,
        Dlss5NeuralBackendMode::FallbackPbrWebGpu
    );
    assert_eq!(state.estimated_vram_mib, 0);
    assert_eq!(
        compute_neural_vram_mib(true, Dlss5NeuralBackendMode::FallbackPbrWebGpu, 0xFF),
        0
    );

    // Enable native runtime, then disable toggle and verify fallback coercion + zero VRAM.
    state.apply_update(UpdateDlss5NeuralGuiSettings {
        native_neural_pt_enabled: Some(true),
        native_runtime_available: Some(true),
        semantic_classes_enabled_mask: Some(0),
        ..UpdateDlss5NeuralGuiSettings::default()
    });
    assert_eq!(state.active_backend, Dlss5NeuralBackendMode::NativeNeuralPt);
    assert_eq!(state.estimated_vram_mib, DLSS5_BASE_NEURAL_VRAM_MIB);

    // Direct inconsistency (disabled toggle with NativeNeuralPt) is repaired by enforce.
    state.native_neural_pt_enabled = false;
    state.enforce_invariants_and_vram();
    assert_eq!(
        state.active_backend,
        Dlss5NeuralBackendMode::FallbackPbrWebGpu
    );
    assert_eq!(state.estimated_vram_mib, 0);

    // Re-enabling toggle without host capability confirmation stays on fallback.
    state.apply_update(UpdateDlss5NeuralGuiSettings {
        native_neural_pt_enabled: Some(true),
        native_runtime_available: None,
        ..UpdateDlss5NeuralGuiSettings::default()
    });
    assert_eq!(
        state.active_backend,
        Dlss5NeuralBackendMode::FallbackPbrWebGpu
    );
}

#[test]
fn state_json_is_pure_ascii_and_digest_is_deterministic() {
    let mut a = G127Dlss5NeuralGuiState::default();
    let mut b = G127Dlss5NeuralGuiState::default();
    let msg = UpdateDlss5NeuralGuiSettings {
        native_neural_pt_enabled: Some(true),
        native_runtime_available: Some(true),
        artist_style_lock_bps: Some(6_500),
        semantic_classes_enabled_mask: Some(0b1010_0101),
        requested_spatial_radius_halving: Some(true),
        temporal_flicker_sensitivity_bps: Some(4_000),
    };
    a.apply_update(msg);
    b.apply_update(msg);
    let da = a.recompute_digest();
    let db = b.recompute_digest();
    assert_eq!(da, db);

    let json = serde_json::to_string(&a).expect("serialize dlss5 state");
    assert!(json.is_ascii());
    let decoded: G127Dlss5NeuralGuiState =
        serde_json::from_str(&json).expect("deserialize dlss5 state");
    assert_eq!(decoded, a);
}
