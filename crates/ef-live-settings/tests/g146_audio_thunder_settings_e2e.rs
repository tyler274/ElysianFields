#![forbid(unsafe_code)]
//! G146 zero-restart hot-reload, VRAM wetness/acoustics monotonicity, and
//! settings envelope tamper-rejection E2E suite for `ef-live-settings`.

use ef_live_settings::{
    GameSettingsV1, GpuVramTier, HardwarePreset, HardwareProfile, HotReloadError,
    HotReloadSettingsSnapshot, MAX_HOT_RELOAD_STYLE_LOCK_BPS, RaytracedAcousticsTier,
    SettingsEnvelope, WeatherWetnessQuality, estimate_vram, plan_dlss5_hot_reload,
};

#[test]
fn g146_hot_reload_works_without_restart_and_clamps_mobile_webgpu() {
    let prev = HotReloadSettingsSnapshot::default();
    let next = HotReloadSettingsSnapshot {
        raytraced_audio_enabled: !prev.raytraced_audio_enabled,
        style_lock_bps: 7_500,
        ..prev
    };
    let plan = plan_dlss5_hot_reload(&prev, &next, GpuVramTier::MobileWebGpu, 0)
        .expect("mobile webgpu hot-reload plan");
    assert!(!plan.restart_required);

    let bad = HotReloadSettingsSnapshot {
        style_lock_bps: MAX_HOT_RELOAD_STYLE_LOCK_BPS + 1,
        ..prev
    };
    assert!(matches!(
        plan_dlss5_hot_reload(&prev, &bad, GpuVramTier::Discrete8GiB, 0),
        Err(HotReloadError::StyleLockOutOfBounds { .. })
    ));
}

#[test]
fn g146_vram_scales_monotonically_with_wetness_and_raytraced_audio() {
    let hw = HardwareProfile::from_preset(HardwarePreset::MidRange_8Gb);
    let mut s_off = GameSettingsV1::default();
    s_off.graphics.weather_wetness_quality = WeatherWetnessQuality::Off;
    s_off.audio.raytraced_acoustics = RaytracedAcousticsTier::Off;

    let mut s_simple = s_off.clone();
    s_simple.graphics.weather_wetness_quality = WeatherWetnessQuality::Simple;
    s_simple.audio.raytraced_acoustics = RaytracedAcousticsTier::Medium;

    let mut s_full = s_off.clone();
    s_full.graphics.weather_wetness_quality = WeatherWetnessQuality::RivuletsFull;
    s_full.audio.raytraced_acoustics = RaytracedAcousticsTier::Ultra;

    let v_off = estimate_vram(&hw, &s_off);
    let v_simple = estimate_vram(&hw, &s_simple);
    let v_full = estimate_vram(&hw, &s_full);
    assert!(v_off.total_estimated_mb < v_simple.total_estimated_mb);
    assert!(v_simple.total_estimated_mb < v_full.total_estimated_mb);
}

#[test]
fn g146_settings_envelope_round_trips_and_rejects_tampering() {
    let settings = GameSettingsV1::default();
    let json = settings.save_to_string().expect("encode envelope");
    let decoded = GameSettingsV1::load_from_string(&json).expect("decode envelope");
    assert_eq!(decoded, settings);

    let mut env: SettingsEnvelope = serde_json::from_str(&json).expect("parse envelope");
    env.fnv1a_64_hex = "0000000000000000".to_owned();
    let tampered = serde_json::to_string(&env).expect("re-encode tampered");
    assert!(GameSettingsV1::load_from_string(&tampered).is_err());
}
