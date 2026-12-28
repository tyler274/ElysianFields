//! Clean-room E2E tests for zero-restart live settings transitions, VRAM estimation
//! bounds under adversarial inputs, and deterministic JSON profile round-tripping.

#![forbid(unsafe_code)]

use ef_live_settings::vram_estimator::{
    compute_bounded_fps, estimate_frame_times_ms, render_scale_percent,
};
use ef_live_settings::{
    GameSettingsV1, GraphicsPreset, HardwarePreset, HardwareProfile, MIN_ESTIMATED_FPS,
    clamp_estimated_fps, estimate_fps, estimate_vram,
};

#[test]
fn g148_adversarial_hardware_and_float_inputs_stay_strictly_finite() {
    let reference = GameSettingsV1::from_preset(GraphicsPreset::Medium);
    let high = GameSettingsV1::from_preset(GraphicsPreset::Cinematic);

    for bad in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -999.0,
        0.0,
        f32::MAX,
    ] {
        let mut hw = HardwareProfile::from_preset(HardwarePreset::MidRange_8Gb);
        hw.measured_gpu_ms = bad;
        hw.measured_cpu_ms = bad;
        hw.measured_baseline_fps = bad;
        if bad.is_sign_negative() {
            hw.total_vram_mb = 0;
        }

        let vram = estimate_vram(&hw, &high);
        assert!(vram.usage_ratio.is_finite());
        assert!(vram.usage_ratio >= 0.0);

        let (cpu_ms, gpu_ms) = estimate_frame_times_ms(&hw, &high);
        assert!(cpu_ms.is_finite() && (0.5..=1_000.0).contains(&cpu_ms));
        assert!(gpu_ms.is_finite() && (0.5..=1_000.0).contains(&gpu_ms));

        let fps_est = estimate_fps(&hw, &high, &reference);
        assert!(fps_est.estimated_fps.is_finite());
        assert!(fps_est.delta_fps.is_finite());
        assert!((MIN_ESTIMATED_FPS..=500.0).contains(&fps_est.estimated_fps));
        assert!(fps_est.estimated_cpu_ms.is_finite());
        assert!(fps_est.estimated_gpu_ms.is_finite());

        let clamped = clamp_estimated_fps(bad);
        assert!(clamped.is_finite() && (MIN_ESTIMATED_FPS..=500.0).contains(&clamped));

        let bounded = compute_bounded_fps(bad, bad, bad);
        assert!(bounded.is_finite() && (MIN_ESTIMATED_FPS..=500.0).contains(&bounded));

        let pct = render_scale_percent(bad);
        assert!((50..=200).contains(&pct));
    }
}

#[test]
fn g148_zero_restart_quality_tier_sweep_is_monotonic_and_roundtrips() {
    let hw = HardwareProfile::from_preset(HardwarePreset::DesktopRtx4090_24Gb);
    let presets = [
        GraphicsPreset::Low,
        GraphicsPreset::Medium,
        GraphicsPreset::High,
        GraphicsPreset::Ultra,
        GraphicsPreset::Cinematic,
    ];

    let mut prev_vram = 0u64;
    let mut prev_settings = GameSettingsV1::from_preset(GraphicsPreset::Low);

    for preset in presets {
        let current = GameSettingsV1::from_preset(preset);
        assert!(current.validate().is_ok());

        // Switching across every quality tier must never require an app restart.
        let diff = prev_settings.requires_restart(&current);
        assert!(
            diff.iter().all(|p| !p.requires_app_restart),
            "preset {preset:?} demanded restart"
        );

        let vram = estimate_vram(&hw, &current);
        assert!(
            vram.total_estimated_mb >= prev_vram,
            "VRAM dropped moving to {preset:?}: {} < {prev_vram}",
            vram.total_estimated_mb
        );

        // Deterministic JSON profile round-trip.
        let json_a = serde_json::to_string(&current).expect("serialize settings");
        let parsed: GameSettingsV1 = serde_json::from_str(&json_a).expect("deserialize settings");
        let json_b = serde_json::to_string(&parsed).expect("reserialize settings");
        assert_eq!(json_a, json_b);
        assert_eq!(parsed, current);

        prev_vram = vram.total_estimated_mb;
        prev_settings = current;
    }

    // Reverting straight from Cinematic back to Low is also zero-restart.
    let low_again = GameSettingsV1::from_preset(GraphicsPreset::Low);
    assert!(
        prev_settings
            .requires_restart(&low_again)
            .iter()
            .all(|p| !p.requires_app_restart)
    );
}
