//! G142.11 regression tests verifying reconciled tier coverage, 1-to-1
//! `HardwarePreset` mapping, shared `VramStatus` warning-band consistency,
//! and zero-restart hot-reload clamping across all 7 `GpuVramTier` variants.

#![forbid(unsafe_code)]

use ef_live_settings::dlss5_hot_reload_and_vram_budget::{
    BASE_SCENE_VRAM_MIB, Dlss5NeuralMode, GpuVramTier, HotReloadSettingsSnapshot,
    NEURAL_PT_VRAM_COST_MIB, RAYTRACED_AUDIO_VRAM_COST_MIB, evaluate_dlss5_vram_budget,
    plan_dlss5_hot_reload,
};
use ef_live_settings::vram_estimator::{
    HardwarePreset, HardwareProfile, VramStatus, classify_vram_status, green_headroom_floor,
};

#[test]
fn hardware_presets_map_bijectively_to_gpu_vram_tiers() {
    let presets = [
        HardwarePreset::IntegratedWebGpu_2Gb,
        HardwarePreset::MobileSoc_4Gb,
        HardwarePreset::Laptop_6Gb,
        HardwarePreset::MidRange_8Gb,
        HardwarePreset::DesktopRtx4090_24Gb,
    ];
    for preset in presets {
        let profile = HardwareProfile::from_preset(preset);
        let tier = GpuVramTier::from_hardware_preset(preset);
        assert_eq!(u64::from(tier.total_mib()), profile.total_vram_mb);
        assert_eq!(tier.is_discrete(), profile.is_discrete);
    }

    // All 7 tiers in GpuVramTier::ALL strictly ascend in total and usable capacity.
    let mut prev_total = 0_u32;
    let mut prev_usable = 0_u32;
    for tier in GpuVramTier::ALL {
        assert!(tier.total_mib() > prev_total);
        assert!(tier.usable_budget_mib() > prev_usable);
        prev_total = tier.total_mib();
        prev_usable = tier.usable_budget_mib();
    }

    // Verify new MobileSoc4GiB and Laptop6GiB capacities and from_rank round-trip.
    assert_eq!(GpuVramTier::from_rank(5), GpuVramTier::MobileSoc4GiB);
    assert_eq!(GpuVramTier::MobileSoc4GiB.total_mib(), 4_096);
    assert_eq!(GpuVramTier::MobileSoc4GiB.usable_budget_mib(), 3_687);
    assert_eq!(GpuVramTier::from_rank(6), GpuVramTier::Laptop6GiB);
    assert_eq!(GpuVramTier::Laptop6GiB.total_mib(), 6_144);
    assert_eq!(GpuVramTier::Laptop6GiB.usable_budget_mib(), 5_530);
}

#[test]
fn mobile_and_laptop_neural_pt_clamping_and_zero_restarts() {
    let full_neural_mib =
        BASE_SCENE_VRAM_MIB + RAYTRACED_AUDIO_VRAM_COST_MIB + NEURAL_PT_VRAM_COST_MIB;
    assert_eq!(full_neural_mib, 4_864);

    // Both MobileWebGpu and MobileSoc4GiB clamp NativeSolariNeuralPt unconditionally.
    for tier in [GpuVramTier::MobileWebGpu, GpuVramTier::MobileSoc4GiB] {
        assert!(tier.is_mobile_or_webgpu());
        assert!(!tier.is_discrete());
        let d = evaluate_dlss5_vram_budget(tier, Dlss5NeuralMode::NativeSolariNeuralPt, true, 0);
        assert!(d.clamped_for_vram);
        assert_eq!(
            d.effective_mode,
            Dlss5NeuralMode::MobileWebGpuNativePbrFallback
        );
        assert!(d.within_budget);
    }

    // Laptop6GiB (5_530 usable) fits 4_864 MiB and clamps at extra_cache_mib = 667.
    let laptop_fit = evaluate_dlss5_vram_budget(
        GpuVramTier::Laptop6GiB,
        Dlss5NeuralMode::NativeSolariNeuralPt,
        true,
        666,
    );
    assert!(!laptop_fit.clamped_for_vram);
    assert_eq!(laptop_fit.estimated_vram_mib, 5_530);
    assert!(laptop_fit.within_budget);

    let laptop_clamp = evaluate_dlss5_vram_budget(
        GpuVramTier::Laptop6GiB,
        Dlss5NeuralMode::NativeSolariNeuralPt,
        true,
        667,
    );
    assert!(laptop_clamp.clamped_for_vram);
    assert_eq!(
        laptop_clamp.effective_mode,
        Dlss5NeuralMode::MobileWebGpuNativePbrFallback
    );
    assert!(laptop_clamp.within_budget);

    // Hot-reload across every tier requires zero restarts.
    let prev = HotReloadSettingsSnapshot::default();
    for tier in GpuVramTier::ALL {
        let plan = plan_dlss5_hot_reload(&prev, &prev, tier, 0).expect("valid hot reload");
        assert!(!plan.restart_required);
    }
}

#[test]
fn shared_warning_bands_agree_across_all_seven_tiers() {
    for tier in GpuVramTier::ALL {
        let budget = tier.usable_budget_mib();
        let green_floor = green_headroom_floor(u64::from(budget), tier.is_discrete()) as u32;
        let probes = [
            0_u32,
            budget.saturating_sub(green_floor),
            budget.saturating_sub(green_floor).saturating_add(1),
            budget,
            budget.saturating_add(1),
            u32::MAX,
        ];
        for est in probes {
            assert_eq!(
                tier.classify_usage_status(est),
                classify_vram_status(u64::from(est), u64::from(budget), tier.is_discrete())
            );
        }
        assert_eq!(tier.classify_usage_status(0), VramStatus::Green);
        assert_eq!(tier.classify_usage_status(budget + 1), VramStatus::Red);
        assert_eq!(tier.classify_usage_status(u32::MAX), VramStatus::Red);
    }
}
