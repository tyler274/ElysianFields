#![forbid(unsafe_code)]

use ef_live_settings::{
    Dlss5NeuralMode, GpuVramTier, HardwarePreset, HotReloadSettingsSnapshot,
    build_zero_restart_vram_report, summarize_vram_tiers_report,
};

#[test]
fn zero_restart_vram_report_covers_all_seven_tiers_and_clamps_mobile() {
    let snapshot = HotReloadSettingsSnapshot {
        neural_mode: Dlss5NeuralMode::NativeSolariNeuralPt,
        raytraced_audio_enabled: true,
        ..HotReloadSettingsSnapshot::default()
    };

    let r1 = build_zero_restart_vram_report(&snapshot, 0);
    let r2 = summarize_vram_tiers_report(snapshot.neural_mode, true, 0);
    assert_eq!(r1, r2);
    assert_eq!(r1.rows.len(), GpuVramTier::ALL.len());

    // Ascending order matches GpuVramTier::ALL.
    let mut prev_total = 0u32;
    for (row, expected_tier) in r1.rows.iter().zip(GpuVramTier::ALL.iter()) {
        assert_eq!(row.tier, *expected_tier);
        assert!(row.total_mib > prev_total);
        assert_eq!(row.usable_budget_mib, expected_tier.usable_budget_mib());
        prev_total = row.total_mib;

        if row.is_mobile_or_webgpu {
            assert_ne!(
                row.clamp_decision.effective_mode,
                Dlss5NeuralMode::NativeSolariNeuralPt
            );
        }
    }

    // All 5 HardwarePreset variants map cleanly onto GpuVramTier::ALL.
    for preset in [
        HardwarePreset::IntegratedWebGpu_2Gb,
        HardwarePreset::MobileSoc_4Gb,
        HardwarePreset::Laptop_6Gb,
        HardwarePreset::MidRange_8Gb,
        HardwarePreset::DesktopRtx4090_24Gb,
    ] {
        let mapped = GpuVramTier::from_hardware_preset(preset);
        assert!(r1.rows.iter().any(|row| row.tier == mapped));
    }
}

#[test]
fn zero_restart_vram_report_handles_u32_max_extra_cache_and_changes_digest() {
    let base = summarize_vram_tiers_report(Dlss5NeuralMode::Off, false, 0);
    let saturated =
        summarize_vram_tiers_report(Dlss5NeuralMode::NativeSolariNeuralPt, true, u32::MAX);
    assert_ne!(base.digest, saturated.digest);
    for row in &saturated.rows {
        assert!(!row.clamp_decision.within_budget);
    }
}
