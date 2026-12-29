//! Focused audit and regression tests for `ef-live-settings`.

#![forbid(unsafe_code)]

use ef_live_settings::{
    DEFAULT_REVERT_TIMEOUT_S, DecklistVisibility, DisplayRevertGuard, GameSettingsV1,
    GraphicsPreset, HardwarePreset, HardwareProfile, HotReloadError, HotReloadSettingsSnapshot,
    RevertEvent, estimate_fps, estimate_vram,
};

#[test]
fn requires_restart_detects_non_finite_float_transitions() {
    let base = GameSettingsV1::default();
    let mut nan_cand = base.clone();
    nan_cand.display.render_scale = f32::NAN;
    nan_cand.audio.master_db = f32::INFINITY;
    nan_cand.ux.font_scale = f32::NEG_INFINITY;

    let keys: Vec<String> = base
        .requires_restart(&nan_cand)
        .into_iter()
        .map(|p| p.key)
        .collect();
    assert!(keys.contains(&"display.render_scale".to_owned()));
    assert!(keys.contains(&"audio.master_db".to_owned()));
    assert!(keys.contains(&"ux.font_scale".to_owned()));
    // Zero restart required for every live-settings field.
    assert!(
        base.requires_restart(&nan_cand)
            .iter()
            .all(|p| !p.requires_app_restart)
    );

    // Two NaN values on the same field are treated as unchanged.
    let mut nan_b = nan_cand.clone();
    nan_b.display.render_scale = f32::NAN;
    assert!(
        !nan_cand
            .requires_restart(&nan_b)
            .iter()
            .any(|p| p.key == "display.render_scale")
    );
}

#[test]
fn estimator_stays_finite_under_extreme_hardware_and_settings() {
    let mut profile = HardwareProfile::from_preset(HardwarePreset::MidRange_8Gb);
    profile.measured_gpu_ms = f32::MAX;
    profile.measured_cpu_ms = f32::NAN;
    profile.total_vram_mb = 2_048;
    profile.os_reserved_mb = 4_096; // underflow check -> 0 available

    let mut candidate = GameSettingsV1::from_preset(GraphicsPreset::Cinematic);
    candidate.display.render_scale = f32::INFINITY;
    let reference = GameSettingsV1::default();

    let vram = estimate_vram(&profile, &candidate);
    assert!(vram.usage_ratio.is_finite());
    assert_eq!(vram.available_budget_mb, 0);

    let fps = estimate_fps(&profile, &candidate, &reference);
    assert!(fps.estimated_fps.is_finite());
    assert!(fps.estimated_cpu_ms.is_finite());
    assert!(fps.estimated_gpu_ms.is_finite());
    assert!(fps.delta_fps.is_finite());
    if let Some(w) = &fps.warning {
        assert!(w.is_ascii());
    }
    for d in &fps.per_setting_deltas {
        assert!(d.delta_fps.is_finite());
        assert!(d.tooltip.is_ascii());
    }
}

#[test]
fn decklist_visibility_defaults_closed_and_revert_guard_rejects_invalid_dt() {
    assert_eq!(
        GameSettingsV1::default().ux.decklist_visibility_default,
        DecklistVisibility::Closed
    );
    assert_eq!(
        HotReloadSettingsSnapshot::default().decklist_visibility,
        DecklistVisibility::Closed
    );

    let mut guard = DisplayRevertGuard::with_timeout(f32::NAN);
    assert_eq!(guard.timeout_seconds(), DEFAULT_REVERT_TIMEOUT_S);

    let prev = GameSettingsV1::default();
    let mut cand1 = prev.clone();
    cand1.display.width = 2560;
    let mut cand2 = prev.clone();
    cand2.display.width = 3840;

    guard.begin_change(prev.clone(), cand1.clone());
    // Chained edit preserves original `prev` baseline.
    guard.begin_change(cand1, cand2);

    for bad_dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
        assert_eq!(guard.tick(bad_dt), RevertEvent::InvalidDeltaTime);
        assert!(guard.is_pending());
        assert_eq!(guard.remaining_seconds(), Some(DEFAULT_REVERT_TIMEOUT_S));
    }

    let reverted = guard.tick(DEFAULT_REVERT_TIMEOUT_S);
    assert_eq!(reverted, RevertEvent::Reverted { restored: prev });

    // Error Display strings remain pure ASCII.
    let err = HotReloadError::StyleLockOutOfBounds { value: 10_001 };
    assert!(err.to_string().is_ascii());
}
