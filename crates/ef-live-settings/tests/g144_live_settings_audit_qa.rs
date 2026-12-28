#![forbid(unsafe_code)]
//! Audit QA tests for `ef-live-settings` 7-tier VRAM parity, zero-restart
//! hot-reload invariants, and non-finite float sanitization.

use ef_live_settings::{
    Dlss5NeuralMode, GameSettingsV1, GpuVramTier, HotReloadError, HotReloadSettingsSnapshot,
    MAX_ESTIMATED_FPS, MAX_FONT_SCALE, MAX_HOT_RELOAD_STYLE_LOCK_BPS, MAX_RENDER_SCALE,
    MAX_VOLUME_DB, MIN_ESTIMATED_FPS, MIN_FONT_SCALE, MIN_RENDER_SCALE, MIN_VOLUME_DB,
    OS_VRAM_HEADROOM_BPS, build_zero_restart_vram_report, clamp_estimated_fps,
    evaluate_dlss5_vram_budget, plan_dlss5_hot_reload,
};

#[test]
fn non_finite_settings_sanitize_and_validate_fails_closed() {
    let mut dirty = GameSettingsV1::default();
    dirty.display.render_scale = f32::NAN;
    dirty.audio.master_db = f32::INFINITY;
    dirty.audio.music_db = f32::NEG_INFINITY;
    dirty.ux.font_scale = f32::NAN;
    assert!(dirty.validate().is_err());

    let clean = dirty.sanitized();
    assert!(clean.display.render_scale.is_finite());
    assert!((MIN_RENDER_SCALE..=MAX_RENDER_SCALE).contains(&clean.display.render_scale));
    assert!((MIN_VOLUME_DB..=MAX_VOLUME_DB).contains(&clean.audio.master_db));
    assert!((MIN_VOLUME_DB..=MAX_VOLUME_DB).contains(&clean.audio.music_db));
    assert!((MIN_FONT_SCALE..=MAX_FONT_SCALE).contains(&clean.ux.font_scale));
    assert!(clean.validate().is_ok());

    assert_eq!(clamp_estimated_fps(f32::NAN), MIN_ESTIMATED_FPS);
    assert_eq!(clamp_estimated_fps(f32::NEG_INFINITY), MIN_ESTIMATED_FPS);
    assert_eq!(clamp_estimated_fps(f32::INFINITY), MIN_ESTIMATED_FPS);
    assert_eq!(clamp_estimated_fps(9_999.0), MAX_ESTIMATED_FPS);
}

#[test]
fn seven_tier_vram_budget_and_hot_reload_require_zero_restarts() {
    let mut prev_total = 0;
    for tier in GpuVramTier::ALL {
        let total = tier.total_mib();
        assert!(total > prev_total, "tiers must strictly ascend");
        prev_total = total;
        let expected_usable =
            total - ((u64::from(total) * u64::from(OS_VRAM_HEADROOM_BPS)) / 10_000) as u32;
        assert_eq!(tier.usable_budget_mib(), expected_usable);
    }

    // Mobile/WebGPU tiers must clamp NativeSolariNeuralPt down to fallback.
    for mobile in [GpuVramTier::MobileWebGpu, GpuVramTier::MobileSoc4GiB] {
        let dec =
            evaluate_dlss5_vram_budget(mobile, Dlss5NeuralMode::NativeSolariNeuralPt, true, 0);
        assert!(dec.clamped_for_vram);
        assert_eq!(
            dec.effective_mode,
            Dlss5NeuralMode::MobileWebGpuNativePbrFallback
        );
    }

    // Extreme extra cache saturates safely without wrapping.
    let sat = evaluate_dlss5_vram_budget(
        GpuVramTier::Discrete24GiBRtx4090,
        Dlss5NeuralMode::NativeSolariNeuralPt,
        true,
        u32::MAX,
    );
    assert!(sat.clamped_for_vram);
    assert!(!sat.within_budget);

    // Hot-reload rejects out-of-range style-lock BPS and always sets restart_required=false.
    let prev = HotReloadSettingsSnapshot::default();
    let bad_next = HotReloadSettingsSnapshot {
        style_lock_bps: MAX_HOT_RELOAD_STYLE_LOCK_BPS + 1,
        ..prev
    };
    assert_eq!(
        plan_dlss5_hot_reload(&prev, &bad_next, GpuVramTier::Discrete24GiBRtx4090, 0),
        Err(HotReloadError::StyleLockOutOfBounds {
            value: MAX_HOT_RELOAD_STYLE_LOCK_BPS + 1,
        })
    );

    let ok_next = HotReloadSettingsSnapshot {
        auto_pass_enabled: !prev.auto_pass_enabled,
        ..prev
    };
    let plan = plan_dlss5_hot_reload(&prev, &ok_next, GpuVramTier::Discrete12GiB, 0)
        .expect("valid hot-reload plan");
    assert!(!plan.restart_required);

    let report_a = build_zero_restart_vram_report(&prev, 0);
    let report_b = build_zero_restart_vram_report(&prev, 0);
    assert_eq!(report_a.rows.len(), 7);
    assert_eq!(report_a.digest, report_b.digest);
}
