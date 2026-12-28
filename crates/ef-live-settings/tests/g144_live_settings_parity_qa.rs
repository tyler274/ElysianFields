#![forbid(unsafe_code)]

//! G144 QA verifying zero-restart hot-reload transitions across all 7 canonical
//! GPU VRAM tiers (`2..=24 GiB`), style-lock clamping, and mobile fallback parity.

use ef_live_settings::{
    CHANGE_FLAG_NEURAL_MODE, Dlss5NeuralMode, GpuVramTier, HotReloadSettingsSnapshot,
    MAX_HOT_RELOAD_STYLE_LOCK_BPS, build_zero_restart_vram_report, evaluate_dlss5_vram_budget,
    plan_dlss5_hot_reload,
};

#[test]
fn all_seven_vram_tiers_match_10pct_reserve_and_zero_restart_switching() {
    let expected_totals: [u32; 7] = [2_048, 4_096, 6_144, 8_192, 12_288, 16_384, 24_576];
    let expected_usable: [u32; 7] = [1_844, 3_687, 5_530, 7_373, 11_060, 14_746, 22_119];
    assert_eq!(GpuVramTier::ALL.len(), 7);

    for (idx, &tier) in GpuVramTier::ALL.iter().enumerate() {
        assert_eq!(tier.total_mib(), expected_totals[idx]);
        assert_eq!(tier.usable_budget_mib(), expected_usable[idx]);

        let decision =
            evaluate_dlss5_vram_budget(tier, Dlss5NeuralMode::NativeSolariNeuralPt, true, 0);
        if tier.is_mobile_or_webgpu() {
            assert_eq!(
                decision.effective_mode,
                Dlss5NeuralMode::MobileWebGpuNativePbrFallback
            );
        } else {
            assert!(decision.within_budget);
        }
    }

    let prev = HotReloadSettingsSnapshot {
        neural_mode: Dlss5NeuralMode::Off,
        ..HotReloadSettingsSnapshot::default()
    };
    let next = HotReloadSettingsSnapshot {
        neural_mode: Dlss5NeuralMode::NativeSolariNeuralPt,
        style_lock_bps: MAX_HOT_RELOAD_STYLE_LOCK_BPS,
        ..prev
    };
    let plan = plan_dlss5_hot_reload(&prev, &next, GpuVramTier::Discrete8GiB, 0)
        .expect("valid hot reload plan");
    assert_eq!(
        plan.changed_flags & CHANGE_FLAG_NEURAL_MODE,
        CHANGE_FLAG_NEURAL_MODE
    );
    assert!(!plan.restart_required);

    let report = build_zero_restart_vram_report(&next, 0);
    assert_eq!(report.rows.len(), 7);
    assert_ne!(report.digest, 0);
}

#[test]
fn hot_reload_rejects_out_of_range_style_lock_bps() {
    let prev = HotReloadSettingsSnapshot::default();
    let bad = HotReloadSettingsSnapshot {
        style_lock_bps: MAX_HOT_RELOAD_STYLE_LOCK_BPS + 1,
        ..prev
    };
    assert!(plan_dlss5_hot_reload(&prev, &bad, GpuVramTier::Discrete8GiB, 0).is_err());
}
