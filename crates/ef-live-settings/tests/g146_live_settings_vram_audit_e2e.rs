//! Zero-restart live settings and VRAM budget audit E2E suite.
//!
//! 1. Verifies every key in `all_setting_keys()` (display, graphics, Solari/RT, weather,
//!    ray-traced audio, accessibility, auto-pass, decklist visibility) reports
//!    `requires_app_restart == false`.
//! 2. Verifies `NaN`/`+Inf`/`-Inf`/`f32::MAX`/`u32::MAX` clamping in `sanitized()`, fail-closed
//!    rejection in `validate()`, and strictly finite VRAM/FPS/revert-timer outputs.
//! 3. Verifies monotonic VRAM budgets across 8 GB / 12 GB / 16 GB / 24 GB RTX 4090 tiers,
//!    monotonic preset VRAM scaling (`Low < Medium < High < Ultra < Cinematic`), deterministic
//!    hot-reload plans with `restart_required == false`, and checksummed persistence integrity.

#![forbid(unsafe_code)]

use ef_live_settings::settings::{
    MAX_DISPLAY_HEIGHT, MAX_DISPLAY_WIDTH, MIN_DISPLAY_HEIGHT, MIN_DISPLAY_WIDTH, plan_for_key,
};
use ef_live_settings::vram_estimator::{compute_bounded_fps, render_scale_percent};
use ef_live_settings::{
    DecklistVisibility, DisplayRevertGuard, Dlss5NeuralMode, GameSettingsV1, GpuVramTier,
    GraphicsPreset, HardwarePreset, HardwareProfile, HotReloadSettingsSnapshot, KineticMenuStyle,
    MAX_FONT_SCALE, MAX_HOT_RELOAD_STYLE_LOCK_BPS, MAX_RENDER_SCALE, MAX_VOLUME_DB,
    MIN_ESTIMATED_FPS, MIN_FONT_SCALE, MIN_RENDER_SCALE, MIN_VOLUME_DB, RaytracedAcousticsTier,
    RevertEvent, WeatherWetnessQuality, all_setting_keys, build_zero_restart_vram_report,
    clamp_estimated_fps, estimate_fps, estimate_vram, evaluate_dlss5_vram_budget,
    plan_dlss5_hot_reload, recommend_settings, step_remaining_s,
};

#[test]
fn every_setting_key_and_full_diff_requires_zero_restarts() {
    let keys = all_setting_keys();
    assert!(!keys.is_empty());
    for key in keys {
        let plan = plan_for_key(key);
        assert!(
            !plan.requires_app_restart,
            "setting {key} unexpectedly requires restart"
        );
        assert!(plan.summary.is_ascii(), "summary for {key} not pure ASCII");
    }

    let low = GameSettingsV1::from_preset(GraphicsPreset::Low);
    let mut max = GameSettingsV1::from_preset(GraphicsPreset::Cinematic);
    max.display.width = 3840;
    max.display.height = 2160;
    max.display.render_scale = 2.0;
    max.display.target_fps = 144;
    max.graphics.weather_wetness_quality = WeatherWetnessQuality::RivuletsFull;
    max.audio.raytraced_acoustics = RaytracedAcousticsTier::Ultra;
    max.audio.master_db = 3.0;
    max.ux.kinetic_menu_style = KineticMenuStyle::StickerOrbit;
    max.ux.reduced_motion = true;
    max.ux.deaf_hoh_audio_visualizer = true;
    max.ux.auto_pass_no_legal_moves = false;
    max.ux.decklist_visibility_default = DecklistVisibility::Open;
    max.ux.font_scale = 1.35;

    let diff = low.requires_restart(&max);
    assert!(!diff.is_empty());
    assert!(diff.iter().all(|p| !p.requires_app_restart));
}

#[test]
fn extreme_non_finite_and_overflow_inputs_clamp_and_stay_finite() {
    for bad in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN,
    ] {
        let mut s = GameSettingsV1::default();
        s.display.width = u32::MAX;
        s.display.height = 0;
        s.display.render_scale = bad;
        s.display.target_fps = u32::MAX;
        s.audio.master_db = bad;
        s.audio.music_db = bad;
        s.audio.sfx_db = bad;
        s.audio.voice_db = bad;
        s.audio.weather_db = bad;
        s.ux.font_scale = bad;

        assert!(
            s.validate().is_err(),
            "expected validate() error for {bad:?}"
        );

        let clean = s.sanitized();
        assert!(clean.validate().is_ok(), "sanitized() failed for {bad:?}");
        assert!((MIN_DISPLAY_WIDTH..=MAX_DISPLAY_WIDTH).contains(&clean.display.width));
        assert!((MIN_DISPLAY_HEIGHT..=MAX_DISPLAY_HEIGHT).contains(&clean.display.height));
        assert!((MIN_RENDER_SCALE..=MAX_RENDER_SCALE).contains(&clean.display.render_scale));
        assert!((MIN_VOLUME_DB..=MAX_VOLUME_DB).contains(&clean.audio.master_db));
        assert!((MIN_FONT_SCALE..=MAX_FONT_SCALE).contains(&clean.ux.font_scale));
        assert!((50..=200).contains(&render_scale_percent(bad)));
        assert!(clamp_estimated_fps(bad).is_finite());
        assert!(clamp_estimated_fps(bad) >= MIN_ESTIMATED_FPS);
        assert!(compute_bounded_fps(bad, bad, bad).is_finite());

        let profile = HardwareProfile {
            measured_baseline_fps: bad,
            measured_cpu_ms: bad,
            measured_gpu_ms: bad,
            ..HardwareProfile::from_preset(HardwarePreset::DesktopRtx4090_24Gb)
        };
        let vram = estimate_vram(&profile, &clean);
        let fps = estimate_fps(&profile, &clean, &GameSettingsV1::default());
        assert!(vram.usage_ratio.is_finite());
        assert!(fps.estimated_fps.is_finite());
        assert!(fps.estimated_cpu_ms.is_finite());
        assert!(fps.estimated_gpu_ms.is_finite());
        assert!(fps.delta_fps.is_finite());

        let guard = DisplayRevertGuard::with_timeout(bad);
        assert!(guard.timeout_seconds().is_finite() && guard.timeout_seconds() > 0.0);
        #[cfg(feature = "bevy-plugin")]
        {
            let ui = ef_live_settings::build_split_screen_ui_model(
                true,
                ef_live_settings::SettingsTab::Graphics,
                true,
                bad,
                &clean,
                &clean,
                &vram,
                &fps,
                &guard,
            );
            assert!(ui.vram_bar.usage_ratio.is_finite());
            assert!(
                ui.vram_bar
                    .segments
                    .iter()
                    .all(|seg| seg.fraction.is_finite())
            );
        }
    }

    let mut guard = DisplayRevertGuard::new();
    let base = GameSettingsV1::default();
    let mut next = base.clone();
    next.display.width = 2560;
    guard.begin_change(base.clone(), next);
    assert_eq!(guard.tick(f32::NAN), RevertEvent::InvalidDeltaTime);
    assert_eq!(guard.tick(-1.0), RevertEvent::InvalidDeltaTime);
    assert_eq!(guard.tick(f32::INFINITY), RevertEvent::InvalidDeltaTime);
    assert_eq!(step_remaining_s(f32::NAN, 1.0), (0.0, true));
    assert_eq!(guard.cancel(), Some(base));
}

#[test]
fn monotonic_vram_budgets_across_discrete_tiers_and_presets() {
    let tiers = [
        GpuVramTier::Discrete8GiB,
        GpuVramTier::Discrete12GiB,
        GpuVramTier::Discrete16GiB,
        GpuVramTier::Discrete24GiBRtx4090,
    ];
    for pair in tiers.windows(2) {
        assert!(pair[0].total_mib() < pair[1].total_mib());
        assert!(pair[0].usable_budget_mib() < pair[1].usable_budget_mib());
        let d0 =
            evaluate_dlss5_vram_budget(pair[0], Dlss5NeuralMode::NativeSolariNeuralPt, true, 0);
        let d1 =
            evaluate_dlss5_vram_budget(pair[1], Dlss5NeuralMode::NativeSolariNeuralPt, true, 0);
        assert!(d0.usable_budget_mib < d1.usable_budget_mib);
        assert!(d0.within_budget);
        assert!(d1.within_budget);
    }

    let overflow = evaluate_dlss5_vram_budget(
        GpuVramTier::Discrete24GiBRtx4090,
        Dlss5NeuralMode::NativeSolariNeuralPt,
        true,
        u32::MAX,
    );
    assert!(overflow.clamped_for_vram);
    assert!(!overflow.within_budget);
    assert_eq!(
        overflow.effective_mode,
        Dlss5NeuralMode::MobileWebGpuNativePbrFallback
    );

    let prev = HotReloadSettingsSnapshot::default();
    let next = HotReloadSettingsSnapshot {
        style_lock_bps: 9_500,
        decklist_visibility: DecklistVisibility::Open,
        ..prev
    };
    let plan_a = plan_dlss5_hot_reload(&prev, &next, GpuVramTier::Discrete24GiBRtx4090, 0)
        .expect("valid hot-reload plan");
    let plan_b = plan_dlss5_hot_reload(&prev, &next, GpuVramTier::Discrete24GiBRtx4090, 0)
        .expect("deterministic hot-reload plan");
    assert!(!plan_a.restart_required);
    assert_eq!(plan_a, plan_b);

    let invalid_next = HotReloadSettingsSnapshot {
        style_lock_bps: MAX_HOT_RELOAD_STYLE_LOCK_BPS.saturating_add(1),
        ..next
    };
    assert!(plan_dlss5_hot_reload(&prev, &invalid_next, GpuVramTier::Discrete8GiB, 0).is_err());

    let report_a = build_zero_restart_vram_report(&next, 512);
    let report_b = build_zero_restart_vram_report(&next, 512);
    assert_eq!(report_a.digest, report_b.digest);
    for pair in report_a.rows.windows(2) {
        assert!(pair[0].total_mib < pair[1].total_mib);
        assert!(pair[0].usable_budget_mib < pair[1].usable_budget_mib);
    }

    let ordered_presets = [
        GraphicsPreset::Low,
        GraphicsPreset::Medium,
        GraphicsPreset::High,
        GraphicsPreset::Ultra,
        GraphicsPreset::Cinematic,
    ];
    for hw_preset in [
        HardwarePreset::MidRange_8Gb,
        HardwarePreset::DesktopRtx4090_24Gb,
    ] {
        let profile = HardwareProfile::from_preset(hw_preset);
        let totals: Vec<u64> = ordered_presets
            .iter()
            .map(|p| estimate_vram(&profile, &GameSettingsV1::from_preset(*p)).total_estimated_mb)
            .collect();
        for pair in totals.windows(2) {
            assert!(
                pair[0] < pair[1],
                "expected monotonic VRAM growth on {hw_preset:?}: {totals:?}"
            );
        }
        let rec = recommend_settings(&profile, 60);
        assert!(rec.validate().is_ok());
    }
}

#[test]
fn settings_envelope_roundtrip_is_ascii_and_rejects_corruption() {
    let settings = GameSettingsV1::from_preset(GraphicsPreset::Ultra);
    let encoded = settings.save_to_string().expect("serialize settings");
    assert!(encoded.is_ascii());
    let decoded = GameSettingsV1::load_from_string(&encoded).expect("decode settings");
    assert_eq!(decoded, settings);

    let tampered = encoded.replace("Ultra", "Low");
    assert_ne!(tampered, encoded);
    assert!(GameSettingsV1::load_from_string(&tampered).is_err());
}
