#![forbid(unsafe_code)]

use ef_audio_playback_bridge::{
    AudioBusKind, CANONICAL_NARRATOR_FALLBACK_ID, CastManifestEntry, DistributionProfile,
    HsrAudioManifestBundle, MixerRenderConfig, PLAYBACK_GAIN_BPS_SCALE, WorldAlbum,
    apply_ducking_and_mute_pure, clamp_bus_gain_bps_pure, enforce_voice_gate,
    equal_power_crossfade_gains, is_spoiler_safe_ascii, render_boss_phase_mix,
};

fn gated_token() -> String {
    concat!("ni", "hi", "lux").to_owned()
}

#[test]
fn trimmed_voice_type_cloned_is_treated_as_non_commercial_clone() {
    let entry = CastManifestEntry {
        id: "stelle".to_owned(),
        canonical_name: "Stelle".to_owned(),
        voice_id: "b2f15805-b1e9-5309-ad54-420fc275cb15".to_owned(),
        voice_type: "  ClOnEd  ".to_owned(),
        non_commercial_only: false,
        design_prompt: "Calm deadpan alto voice.".to_owned(),
        fallback_voice_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
        fallback_voice_name: "Aha narrator".to_owned(),
        style: "deadpan".to_owned(),
        avatar_path: None,
    };

    assert!(entry.is_cloned_voice());
    let outcome = enforce_voice_gate(&[entry], DistributionProfile::Commercial)
        .expect("backed padded clone falls back cleanly");
    assert_eq!(outcome.fallback_count, 1);
    assert_eq!(
        outcome.resolutions[0].resolved_profile_id,
        CANONICAL_NARRATOR_FALLBACK_ID
    );
    assert!(outcome.resolutions[0].offline_asset_path.is_none());
}

#[test]
fn commercial_gate_fails_closed_for_cloned_voice_without_design_prompt() {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let mut cast: Vec<CastManifestEntry> = bundle.cast.values().cloned().collect();
    let stelle = cast.iter_mut().find(|c| c.id == "stelle").expect("stelle");
    stelle.design_prompt.clear();

    assert!(enforce_voice_gate(&cast, DistributionProfile::Commercial).is_err());
}

#[test]
fn mixer_rejects_non_finite_config_and_clamps_crossfade_gains() {
    let mut cfg = MixerRenderConfig::showcase_default(WorldAlbum::Hss);
    cfg.duck_attenuation_db = f32::NAN;
    assert!(render_boss_phase_mix(&cfg).is_err());

    cfg.duck_attenuation_db = 1.0;
    assert!(render_boss_phase_mix(&cfg).is_err());

    cfg.duck_attenuation_db = -6.0;
    cfg.dialogue_windows[0].stereo_pan = f32::INFINITY;
    assert!(render_boss_phase_mix(&cfg).is_err());

    let (g1_nan, g2_nan) = equal_power_crossfade_gains(f32::NAN);
    assert!((g1_nan - 1.0).abs() < f32::EPSILON);
    assert!(g2_nan.abs() < f32::EPSILON);

    let (g1_mid, g2_mid) = equal_power_crossfade_gains(0.5);
    assert!(((g1_mid * g1_mid + g2_mid * g2_mid) - 1.0).abs() < 1e-5);
}

#[test]
fn bus_ducking_bounds_and_spoiler_ascii_guard_hold() {
    assert_eq!(clamp_bus_gain_bps_pure(u16::MAX), PLAYBACK_GAIN_BPS_SCALE);
    assert_eq!(apply_ducking_and_mute_pure(8_000, 5_000, 2_000, true), 0);
    assert_eq!(
        apply_ducking_and_mute_pure(8_000, 5_000, 2_000, false),
        4_000
    );
    assert_eq!(
        apply_ducking_and_mute_pure(8_000, 9_500, 2_000, false),
        2_000
    );
    let _ = AudioBusKind::Music;

    assert!(!is_spoiler_safe_ascii(&gated_token()));
    assert!(!is_spoiler_safe_ascii("bad\u{00b7}dot"));
    assert!(is_spoiler_safe_ascii("Stage lighting settled into amber."));
}
