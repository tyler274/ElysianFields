//! Integration tests for DLSS 5 zero-restart hot-reload planning and checked
//! integer-MiB VRAM budget clamping across GPU tiers.

use ef_live_settings::{
    CHANGE_FLAG_AUTO_PASS, CHANGE_FLAG_DECKLIST_VIS, CHANGE_FLAG_RT_AUDIO, CHANGE_FLAG_STYLE_LOCK,
    DecklistVisibility, Dlss5NeuralMode, GpuVramTier, HotReloadError, HotReloadSettingsSnapshot,
    MAX_HOT_RELOAD_STYLE_LOCK_BPS, evaluate_dlss5_vram_budget, hot_reload_snapshot_digest,
    plan_dlss5_hot_reload,
};

#[test]
fn hot_reload_transitions_require_zero_restarts_and_track_changed_flags() {
    let prev = HotReloadSettingsSnapshot::default();
    let next = HotReloadSettingsSnapshot {
        style_lock_bps: 9_200,
        raytraced_audio_enabled: false,
        auto_pass_enabled: false,
        decklist_visibility: DecklistVisibility::Open,
        ..prev
    };

    let plan = plan_dlss5_hot_reload(&prev, &next, GpuVramTier::Discrete24GiBRtx4090, 0)
        .expect("valid plan");
    assert!(!plan.restart_required);
    assert_eq!(
        plan.vram_decision.effective_mode,
        Dlss5NeuralMode::NativeSolariNeuralPt
    );
    assert!(!plan.vram_decision.clamped_for_vram);
    assert!(plan.vram_decision.within_budget);
    assert_eq!(
        plan.changed_flags,
        CHANGE_FLAG_STYLE_LOCK
            | CHANGE_FLAG_RT_AUDIO
            | CHANGE_FLAG_AUTO_PASS
            | CHANGE_FLAG_DECKLIST_VIS
    );
    assert_ne!(plan.previous_digest, plan.next_digest);
    assert_eq!(plan.previous_digest, hot_reload_snapshot_digest(&prev));

    // Reject out-of-bounds style-lock BPS.
    let bad = HotReloadSettingsSnapshot {
        style_lock_bps: MAX_HOT_RELOAD_STYLE_LOCK_BPS + 1,
        ..next
    };
    assert_eq!(
        plan_dlss5_hot_reload(&prev, &bad, GpuVramTier::Discrete24GiBRtx4090, 0),
        Err(HotReloadError::StyleLockOutOfBounds {
            value: MAX_HOT_RELOAD_STYLE_LOCK_BPS + 1
        })
    );
}

#[test]
fn vram_budget_clamps_mobile_webgpu_and_saturated_tiers_without_overflow() {
    for tier in [
        GpuVramTier::Discrete8GiB,
        GpuVramTier::Discrete12GiB,
        GpuVramTier::Discrete16GiB,
        GpuVramTier::Discrete24GiBRtx4090,
    ] {
        let d = evaluate_dlss5_vram_budget(tier, Dlss5NeuralMode::NativeSolariNeuralPt, true, 0);
        assert_eq!(d.effective_mode, Dlss5NeuralMode::NativeSolariNeuralPt);
        assert!(!d.clamped_for_vram);
        assert!(d.within_budget);
    }

    // Mobile/WebGPU auto-clamps to NativePbrFallback.
    let mob = evaluate_dlss5_vram_budget(
        GpuVramTier::MobileWebGpu,
        Dlss5NeuralMode::NativeSolariNeuralPt,
        true,
        0,
    );
    assert_eq!(
        mob.effective_mode,
        Dlss5NeuralMode::MobileWebGpuNativePbrFallback
    );
    assert!(mob.clamped_for_vram);

    // Extra cache pushing 8 GiB over budget clamps cleanly without overflow.
    let over = evaluate_dlss5_vram_budget(
        GpuVramTier::Discrete8GiB,
        Dlss5NeuralMode::NativeSolariNeuralPt,
        true,
        3_000,
    );
    assert_eq!(
        over.effective_mode,
        Dlss5NeuralMode::MobileWebGpuNativePbrFallback
    );
    assert!(over.clamped_for_vram);
    assert!(over.within_budget);

    // Extreme u32::MAX saturates safely with zero panic.
    let sat = evaluate_dlss5_vram_budget(
        GpuVramTier::Discrete24GiBRtx4090,
        Dlss5NeuralMode::NativeSolariNeuralPt,
        true,
        u32::MAX,
    );
    assert_eq!(sat.estimated_vram_mib, u32::MAX);
    assert!(sat.clamped_for_vram);
    assert!(!sat.within_budget);
}
