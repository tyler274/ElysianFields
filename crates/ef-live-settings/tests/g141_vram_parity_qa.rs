//! G141 regression tests pinning exact numeric values, OS-reserve deltas,
//! tier coverage, and overflow safety across both VRAM models in
//! `ef-live-settings` (`vram_estimator` and `dlss5_hot_reload_and_vram_budget`).

#![forbid(unsafe_code)]

use ef_live_settings::dlss5_hot_reload_and_vram_budget::{
    BASE_SCENE_VRAM_MIB, Dlss5NeuralMode, GpuVramTier, NEURAL_PT_VRAM_COST_MIB,
    OS_VRAM_HEADROOM_BPS, RAYTRACED_AUDIO_VRAM_COST_MIB, evaluate_dlss5_vram_budget,
};
use ef_live_settings::vram_estimator::{
    HardwarePreset, HardwareProfile, VramStatus, classify_vram_status,
};

#[test]
fn model_a_hardware_profile_budgets_and_headroom_floors() {
    let cases = [
        (
            HardwarePreset::DesktopRtx4090_24Gb,
            24_576_u64,
            1_280_u64,
            23_296_u64,
            1_024_u64,
            true,
        ),
        (HardwarePreset::MidRange_8Gb, 8_192, 896, 7_296, 1_024, true),
        (HardwarePreset::Laptop_6Gb, 6_144, 768, 5_376, 1_024, true),
        (
            HardwarePreset::MobileSoc_4Gb,
            4_096,
            1_024,
            3_072,
            614,
            false,
        ),
        (
            HardwarePreset::IntegratedWebGpu_2Gb,
            2_048,
            384,
            1_664,
            332,
            false,
        ),
    ];
    for (preset, total, reserved, usable, green_floor, is_discrete) in cases {
        let profile = HardwareProfile::from_preset(preset);
        assert_eq!(profile.total_vram_mb, total);
        assert_eq!(profile.os_reserved_mb, reserved);
        assert_eq!(profile.available_budget_mb(), usable);
        assert_eq!(profile.green_headroom_floor_mb(), green_floor);
        assert_eq!(profile.is_discrete, is_discrete);
    }
}

#[test]
fn model_b_gpu_vram_tiers_and_reserve_drift_vs_model_a() {
    assert_eq!(OS_VRAM_HEADROOM_BPS, 1_000);
    assert_eq!(BASE_SCENE_VRAM_MIB, 1_536);
    assert_eq!(NEURAL_PT_VRAM_COST_MIB, 3_072);
    assert_eq!(RAYTRACED_AUDIO_VRAM_COST_MIB, 256);

    let tiers = [
        (GpuVramTier::MobileWebGpu, 2_048_u32, 1_844_u32),
        (GpuVramTier::Discrete8GiB, 8_192, 7_373),
        (GpuVramTier::Discrete12GiB, 12_288, 11_060),
        (GpuVramTier::Discrete16GiB, 16_384, 14_746),
        (GpuVramTier::Discrete24GiBRtx4090, 24_576, 22_119),
    ];
    for (tier, total, usable) in tiers {
        assert_eq!(tier.total_mib(), total);
        assert_eq!(tier.usable_budget_mib(), usable);
    }

    // Pin exact OS-reserve drift on the 3 shared nominal capacities.
    let rtx_a =
        HardwareProfile::from_preset(HardwarePreset::DesktopRtx4090_24Gb).available_budget_mb();
    let rtx_b = u64::from(GpuVramTier::Discrete24GiBRtx4090.usable_budget_mib());
    assert_eq!(rtx_a.abs_diff(rtx_b), 1_177);

    let mid_a = HardwareProfile::from_preset(HardwarePreset::MidRange_8Gb).available_budget_mb();
    let mid_b = u64::from(GpuVramTier::Discrete8GiB.usable_budget_mib());
    assert_eq!(mid_a.abs_diff(mid_b), 77);

    let web_a =
        HardwareProfile::from_preset(HardwarePreset::IntegratedWebGpu_2Gb).available_budget_mb();
    let web_b = u64::from(GpuVramTier::MobileWebGpu.usable_budget_mib());
    assert_eq!(web_a.abs_diff(web_b), 180);
}

#[test]
fn vram_status_monotonicity_and_dlss5_overflow_clamping() {
    // classify_vram_status stays monotonic and fails closed at 0 budget / u64::MAX.
    assert_eq!(classify_vram_status(0, 0, true), VramStatus::Red);
    assert_eq!(classify_vram_status(1, 0, false), VramStatus::Red);
    assert_eq!(
        classify_vram_status(u64::MAX, u64::MAX, true),
        VramStatus::Red
    );
    assert_eq!(classify_vram_status(6_272, 7_296, true), VramStatus::Green);
    assert_eq!(classify_vram_status(6_273, 7_296, true), VramStatus::Yellow);
    assert_eq!(classify_vram_status(7_041, 7_296, true), VramStatus::Red);

    // Extra cache saturation never wraps and forces fallback from NativeSolariNeuralPt.
    let sat = evaluate_dlss5_vram_budget(
        GpuVramTier::Discrete24GiBRtx4090,
        Dlss5NeuralMode::NativeSolariNeuralPt,
        true,
        u32::MAX,
    );
    assert_eq!(sat.estimated_vram_mib, u32::MAX);
    assert!(!sat.within_budget);
    assert!(sat.clamped_for_vram);
    assert_eq!(
        sat.effective_mode,
        Dlss5NeuralMode::MobileWebGpuNativePbrFallback
    );

    // MobileWebGpu tier always blocks NativeSolariNeuralPt even with 0 extra cache.
    let mobile = evaluate_dlss5_vram_budget(
        GpuVramTier::MobileWebGpu,
        Dlss5NeuralMode::NativeSolariNeuralPt,
        true,
        0,
    );
    assert!(mobile.clamped_for_vram);
    assert_eq!(
        mobile.effective_mode,
        Dlss5NeuralMode::MobileWebGpuNativePbrFallback
    );
    assert_eq!(
        mobile.estimated_vram_mib,
        BASE_SCENE_VRAM_MIB + RAYTRACED_AUDIO_VRAM_COST_MIB
    );
    assert!(mobile.within_budget);
}
