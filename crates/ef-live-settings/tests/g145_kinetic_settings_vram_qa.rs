//! G145.8 QA suite for `ef-live-settings`:
//! - 7-tier `2G..24G` VRAM estimation clamping and monotonic scaling
//! - Zero-restart settings round-trip, tamper rejection, and reset-to-defaults
//! - 15-second `DisplayRevertGuard` NaN/negative `dt_s` and baseline preservation

#![forbid(unsafe_code)]

use ef_live_settings::settings::{MAX_DISPLAY_WIDTH, MIN_DISPLAY_HEIGHT};
use ef_live_settings::{
    DisplayRevertGuard, Dlss5NeuralMode, GameSettingsV1, GpuVramTier, GraphicsPreset,
    HardwarePreset, HardwareProfile, MAX_FONT_SCALE, MAX_RENDER_SCALE, MAX_VOLUME_DB,
    MIN_FONT_SCALE, MIN_RENDER_SCALE, MIN_VOLUME_DB, RevertEvent, all_setting_keys,
    build_zero_restart_vram_report, clamp_estimated_fps, estimate_vram, evaluate_dlss5_vram_budget,
};

#[test]
fn seven_tier_vram_estimation_scales_monotonically_and_clamps_safely() {
    let expected_total = [2_048, 4_096, 6_144, 8_192, 12_288, 16_384, 24_576];
    let mut prev_usable = 0_u32;
    for (idx, &tier) in GpuVramTier::ALL.iter().enumerate() {
        assert_eq!(tier.total_mib(), expected_total[idx]);
        let usable = tier.usable_budget_mib();
        assert!(usable > prev_usable);
        assert!(usable < tier.total_mib());
        prev_usable = usable;

        let saturated =
            evaluate_dlss5_vram_budget(tier, Dlss5NeuralMode::NativeSolariNeuralPt, true, u32::MAX);
        assert!(!saturated.within_budget);
        assert!(saturated.clamped_for_vram);
        assert_eq!(
            saturated.effective_mode,
            Dlss5NeuralMode::MobileWebGpuNativePbrFallback
        );
    }

    let report = build_zero_restart_vram_report(&Default::default(), 0);
    assert_eq!(report.rows.len(), 7);
    assert_ne!(report.digest, 0);

    // Profile VRAM breakdown matches segment sum across presets.
    let profile = HardwareProfile::from_preset(HardwarePreset::DesktopRtx4090_24Gb);
    let low = estimate_vram(&profile, &GameSettingsV1::from_preset(GraphicsPreset::Low));
    let cine = estimate_vram(
        &profile,
        &GameSettingsV1::from_preset(GraphicsPreset::Cinematic),
    );
    assert_eq!(low.total_estimated_mb, low.sum_segments());
    assert_eq!(cine.total_estimated_mb, cine.sum_segments());
    assert!(cine.total_estimated_mb > low.total_estimated_mb);

    assert_eq!(clamp_estimated_fps(f32::NAN), 1.0);
    assert_eq!(clamp_estimated_fps(f32::INFINITY), 1.0);
    assert_eq!(clamp_estimated_fps(9_999.0), 500.0);
}

#[test]
fn settings_round_trip_sanitization_reset_and_revert_guard_hold() {
    assert_eq!(all_setting_keys().len(), 32);

    let default = GameSettingsV1::default();
    let mut customized = GameSettingsV1::from_preset(GraphicsPreset::Ultra);
    customized.display.width = 2560;
    customized.display.height = 1440;
    customized.display.render_scale = 1.25;
    customized.ux.reduced_motion = true;

    let plans = default.requires_restart(&customized);
    assert!(!plans.is_empty());
    assert!(plans.iter().all(|p| !p.requires_app_restart));

    let encoded = customized.save_to_string().expect("serialize settings");
    let decoded = GameSettingsV1::load_from_string(&encoded).expect("deserialize settings");
    assert_eq!(decoded, customized);

    // Tampered payload fails checksum check.
    let tampered = encoded.replace("2560", "1920");
    assert!(GameSettingsV1::load_from_string(&tampered).is_err());

    // Sanitizer clamps NaN/Inf/extremes back into valid bounds.
    let mut bad = GameSettingsV1::default();
    bad.display.width = u32::MAX;
    bad.display.height = 1;
    bad.display.render_scale = f32::NAN;
    bad.display.target_fps = 1;
    bad.audio.master_db = -999.0;
    bad.audio.music_db = 999.0;
    bad.ux.font_scale = f32::INFINITY;
    let clean = bad.sanitized();
    assert!(clean.validate().is_ok());
    assert_eq!(clean.display.width, MAX_DISPLAY_WIDTH);
    assert_eq!(clean.display.height, MIN_DISPLAY_HEIGHT);
    assert!((MIN_RENDER_SCALE..=MAX_RENDER_SCALE).contains(&clean.display.render_scale));
    assert_eq!(clean.audio.master_db, MIN_VOLUME_DB);
    assert_eq!(clean.audio.music_db, MAX_VOLUME_DB);
    assert!((MIN_FONT_SCALE..=MAX_FONT_SCALE).contains(&clean.ux.font_scale));

    // Reset to defaults produces zero diffs and valid baseline.
    assert!(
        default
            .requires_restart(&GameSettingsV1::default())
            .is_empty()
    );

    // Display revert guard ignores non-finite/negative dt and preserves original baseline.
    let mut guard = DisplayRevertGuard::with_timeout(f32::NAN);
    assert_eq!(guard.timeout_seconds(), 15.0);
    let mut cand1 = default.clone();
    cand1.display.width = 2560;
    let mut cand2 = default.clone();
    cand2.display.width = 3840;
    guard.begin_change(default.clone(), cand1);
    guard.begin_change(cand2.clone(), cand2);
    assert_eq!(guard.tick(f32::NAN), RevertEvent::InvalidDeltaTime);
    assert_eq!(guard.tick(-1.0), RevertEvent::InvalidDeltaTime);
    assert_eq!(
        guard.tick(15.0),
        RevertEvent::Reverted { restored: default }
    );
}
