//! G144 QA regression suite for `ef-gpu-offscreen`:
//! 7-tier VRAM scaling and budget parity against `ef-live-settings`, Scene 14
//! calibration monotonicity and zero-restart invariants, Scene 16 DLSS 5 neural
//! PT CPU fallback coverage across all 8 semantic classes, and offscreen
//! readback descriptor boundary checks.

#![forbid(unsafe_code)]

use ef_gpu_offscreen::{
    COPY_BYTES_PER_ROW_ALIGNMENT, DEFAULT_BYTES_PER_PIXEL, MAX_BYTES_PER_PIXEL, MAX_READBACK_BYTES,
    MAX_TARGET_DIM, SCENE16_DEFAULT_SIZE, SCENE16_MAX_ABS_PARITY_TOL, TargetReadbackBoundError,
    align_row_pitch_256_checked_pure, compute_clamped_readback_layout_pure,
    compute_readback_layout_pure, execute_scene14_cpu_fallback, execute_scene16_cpu_fallback,
    validate_readback_layout_pure,
};
use ef_live_settings::{
    Dlss5NeuralMode, GpuVramTier, HardwarePreset, HardwareProfile, evaluate_dlss5_vram_budget,
    summarize_vram_tiers_report,
};

#[test]
fn seven_tier_vram_scaling_and_hardware_preset_parity_hold() {
    let expected_mib = [2_048, 4_096, 6_144, 8_192, 12_288, 16_384, 24_576];
    for (idx, &tier) in GpuVramTier::ALL.iter().enumerate() {
        assert_eq!(tier.total_mib(), expected_mib[idx]);
        assert!(tier.usable_budget_mib() < tier.total_mib());
        if idx > 0 {
            let prev = GpuVramTier::ALL[idx - 1];
            assert!(tier.total_mib() > prev.total_mib());
            assert!(tier.usable_budget_mib() > prev.usable_budget_mib());
        }
    }

    for preset in [
        HardwarePreset::IntegratedWebGpu_2Gb,
        HardwarePreset::MobileSoc_4Gb,
        HardwarePreset::Laptop_6Gb,
        HardwarePreset::MidRange_8Gb,
        HardwarePreset::DesktopRtx4090_24Gb,
    ] {
        let profile = HardwareProfile::from_preset(preset);
        let tier = GpuVramTier::from_hardware_preset(preset);
        assert_eq!(u64::from(tier.total_mib()), profile.total_vram_mb);
        assert_eq!(tier.is_discrete(), profile.is_discrete);
    }

    let report_a = summarize_vram_tiers_report(Dlss5NeuralMode::NativeSolariNeuralPt, true, 0);
    let report_b = summarize_vram_tiers_report(Dlss5NeuralMode::NativeSolariNeuralPt, true, 0);
    assert_eq!(report_a.digest, report_b.digest);
    assert_eq!(report_a.rows.len(), 7);

    for row in &report_a.rows {
        assert_eq!(row.usable_budget_mib, row.tier.usable_budget_mib());
        if row.is_mobile_or_webgpu {
            assert_eq!(
                row.clamp_decision.effective_mode,
                Dlss5NeuralMode::MobileWebGpuNativePbrFallback
            );
            assert!(row.clamp_decision.clamped_for_vram);
        } else {
            assert_eq!(
                row.clamp_decision.effective_mode,
                Dlss5NeuralMode::NativeSolariNeuralPt
            );
            assert!(!row.clamp_decision.clamped_for_vram);
            assert!(row.clamp_decision.within_budget);
        }

        let saturated = evaluate_dlss5_vram_budget(
            row.tier,
            Dlss5NeuralMode::NativeSolariNeuralPt,
            true,
            u32::MAX,
        );
        assert!(!saturated.within_budget);
        assert!(saturated.clamped_for_vram);
        assert_eq!(
            saturated.effective_mode,
            Dlss5NeuralMode::MobileWebGpuNativePbrFallback
        );
    }
}

#[test]
fn scene14_and_scene16_cpu_fallbacks_stay_deterministic_and_zero_leak() {
    let s14a = execute_scene14_cpu_fallback().expect("scene14 cpu a");
    let s14b = execute_scene14_cpu_fallback().expect("scene14 cpu b");
    assert_eq!(s14a.digest, s14b.digest);
    assert!(s14a.passed);
    assert!(s14a.strictly_monotonic);
    assert_eq!(s14a.total_restart_required, 0);
    assert_eq!(s14a.leaked_bytes, 0);
    assert_eq!(s14a.presets.len(), 5);
    assert!(
        s14a.presets
            .iter()
            .all(|p| p.calibration_ratio >= 0.95 && p.calibration_ratio <= 1.05)
    );

    let s16a =
        execute_scene16_cpu_fallback(SCENE16_DEFAULT_SIZE, SCENE16_DEFAULT_SIZE).expect("s16 a");
    let s16b =
        execute_scene16_cpu_fallback(SCENE16_DEFAULT_SIZE, SCENE16_DEFAULT_SIZE).expect("s16 b");
    assert_eq!(s16a.digest, s16b.digest);
    assert!(s16a.passed);
    assert_eq!(s16a.nan_count, 0);
    assert_eq!(s16a.inf_count, 0);
    assert_eq!(s16a.leaked_bytes, 0);
    assert!(s16a.max_abs_parity_err <= SCENE16_MAX_ABS_PARITY_TOL);
    assert_eq!(s16a.semantic_classes.len(), 8);
    assert!(
        s16a.semantic_classes
            .iter()
            .all(|c| c.pixel_count > 0 && c.mean_luma.is_finite() && c.max_channel.is_finite())
    );
}

#[test]
fn offscreen_descriptor_and_row_pitch_bounds_cover_extremes() {
    assert_eq!(align_row_pitch_256_checked_pure(0), Some(0));
    assert_eq!(
        align_row_pitch_256_checked_pure(1),
        Some(COPY_BYTES_PER_ROW_ALIGNMENT)
    );
    assert_eq!(align_row_pitch_256_checked_pure(u64::MAX), None);
    assert_eq!(
        align_row_pitch_256_checked_pure(u64::MAX - COPY_BYTES_PER_ROW_ALIGNMENT + 2),
        None
    );

    let max_layout =
        compute_readback_layout_pure(MAX_TARGET_DIM, MAX_TARGET_DIM, MAX_BYTES_PER_PIXEL)
            .expect("max target layout fits MAX_READBACK_BYTES");
    assert_eq!(max_layout.total_readback_bytes, MAX_READBACK_BYTES);
    assert_eq!(
        max_layout.padded_row_bytes % COPY_BYTES_PER_ROW_ALIGNMENT,
        0
    );
    assert!(validate_readback_layout_pure(max_layout).is_ok());

    for (w, h, bpp) in [
        (0, 0, 0),
        (u32::MAX, u32::MAX, u32::MAX),
        (1, MAX_TARGET_DIM + 1, DEFAULT_BYTES_PER_PIXEL),
    ] {
        let clamped = compute_clamped_readback_layout_pure(w, h, bpp).expect("clamped valid");
        assert!(validate_readback_layout_pure(clamped).is_ok());
        assert!(clamped.total_readback_bytes <= MAX_READBACK_BYTES);
    }

    assert_eq!(
        compute_readback_layout_pure(MAX_TARGET_DIM + 1, 1, DEFAULT_BYTES_PER_PIXEL),
        Err(TargetReadbackBoundError::InvalidDimension {
            width: MAX_TARGET_DIM + 1,
            height: 1,
        })
    );
}
