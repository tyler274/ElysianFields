#![forbid(unsafe_code)]

//! Estimated 4-tier GPU VRAM budget matrix and zero-restart live profile
//! switching tests.
//!
//! All values reported by `ef_live_settings::estimate_vram` and
//! `ef_live_settings::estimate_fps` are deterministic estimated VRAM budgets
//! and modeled frame-time projections, NOT live GPU hardware benchmarks.

use ef_live_settings::{
    GameSettingsV1, GraphicsPreset, HardwarePreset, HardwareProfile, VramStatus,
    classify_vram_status, estimate_fps, estimate_vram, recommend_settings,
};

struct TierSpec {
    label: &'static str,
    target_fps: u32,
    profile: HardwareProfile,
}

fn four_tier_profiles() -> [TierSpec; 4] {
    let rtx4090 = HardwareProfile::from_preset(HardwarePreset::DesktopRtx4090_24Gb);

    let mut rtx3070 = HardwareProfile::from_preset(HardwarePreset::MidRange_8Gb);
    rtx3070.gpu_name = "RTX 3070 8 GB (estimated profile)".to_string();

    let steam_deck = HardwareProfile {
        gpu_name: "Steam Deck 16 GB UMA (estimated profile)".to_string(),
        total_vram_mb: 16_384,
        os_reserved_mb: 2_048,
        has_hw_rt: false,
        is_discrete: false,
        cpu_threads: 8,
        measured_baseline_fps: 52.0,
        measured_cpu_ms: 8.5,
        measured_gpu_ms: 19.2,
    };

    let webgpu_wasm = HardwareProfile::from_preset(HardwarePreset::IntegratedWebGpu_2Gb);

    [
        TierSpec {
            label: "RTX 4090 24GB",
            target_fps: 120,
            profile: rtx4090,
        },
        TierSpec {
            label: "RTX 3070 8GB",
            target_fps: 60,
            profile: rtx3070,
        },
        TierSpec {
            label: "Steam Deck 16GB UMA",
            target_fps: 30,
            profile: steam_deck,
        },
        TierSpec {
            label: "WebGPU/WASM 2GB",
            target_fps: 30,
            profile: webgpu_wasm,
        },
    ]
}

#[test]
fn four_tier_recommended_profiles_fit_estimated_vram_budgets_with_green_headroom() {
    let tiers = four_tier_profiles();
    let baseline = GameSettingsV1::from_preset(GraphicsPreset::High);

    for tier in &tiers {
        let recommended = recommend_settings(&tier.profile, tier.target_fps);
        recommended
            .validate()
            .unwrap_or_else(|err| panic!("{} produced invalid settings: {err}", tier.label));

        let vram = estimate_vram(&tier.profile, &recommended);
        assert_eq!(
            vram.total_estimated_mb,
            vram.sum_segments(),
            "{}: segment sum mismatch",
            tier.label
        );
        assert!(
            vram.total_estimated_mb <= vram.available_budget_mb,
            "{}: estimated VRAM {} MB exceeds available budget {} MB",
            tier.label,
            vram.total_estimated_mb,
            vram.available_budget_mb
        );
        assert_eq!(
            vram.status,
            classify_vram_status(
                vram.total_estimated_mb,
                vram.available_budget_mb,
                tier.profile.is_discrete
            ),
            "{}: status mismatch",
            tier.label
        );
        assert_eq!(
            vram.status,
            VramStatus::Green,
            "{}: recommended profile must sit in Green estimated VRAM zone (used {} / {} MB)",
            tier.label,
            vram.total_estimated_mb,
            vram.available_budget_mb
        );
        assert!(
            vram.headroom_mb >= 0,
            "{}: negative estimated VRAM headroom {}",
            tier.label,
            vram.headroom_mb
        );

        let fps_est = estimate_fps(&tier.profile, &recommended, &baseline);
        assert!(fps_est.estimated_fps.is_finite());
        assert!(fps_est.estimated_fps >= 1.0);
    }
}

#[test]
fn live_profile_switches_across_all_four_tiers_require_zero_restarts() {
    let tiers = four_tier_profiles();
    let recommended_profiles: Vec<GameSettingsV1> = tiers
        .iter()
        .map(|tier| recommend_settings(&tier.profile, tier.target_fps))
        .collect();

    for (src_idx, src) in recommended_profiles.iter().enumerate() {
        for (dst_idx, dst) in recommended_profiles.iter().enumerate() {
            let plans = src.requires_restart(dst);
            for plan in &plans {
                assert!(
                    !plan.requires_app_restart,
                    "transition {} -> {} key '{}' unexpectedly requested app restart",
                    tiers[src_idx].label, tiers[dst_idx].label, plan.key
                );
            }
            if src_idx == dst_idx {
                assert!(
                    plans.is_empty(),
                    "identical profile {} should emit zero change plans",
                    tiers[src_idx].label
                );
            }
        }
    }
}

#[test]
fn preset_estimated_vram_cost_is_strictly_monotonic_across_all_tiers() {
    let presets = [
        GraphicsPreset::Low,
        GraphicsPreset::Medium,
        GraphicsPreset::High,
        GraphicsPreset::Ultra,
        GraphicsPreset::Cinematic,
    ];

    for tier in &four_tier_profiles() {
        let mut prev_total = 0u64;
        for preset in presets {
            let cfg = GameSettingsV1::from_preset(preset);
            let vram = estimate_vram(&tier.profile, &cfg);
            assert_eq!(vram.total_estimated_mb, vram.sum_segments());
            assert!(
                vram.total_estimated_mb > prev_total,
                "{}: preset {preset:?} estimated VRAM {} MB was not strictly above previous {} MB",
                tier.label,
                vram.total_estimated_mb,
                prev_total
            );
            prev_total = vram.total_estimated_mb;
        }
    }
}
