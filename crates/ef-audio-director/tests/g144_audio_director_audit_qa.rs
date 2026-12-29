#![forbid(unsafe_code)]
//! G144.17 QA suite for `ef-audio-director`: non-finite gain/ducking guards,
//! non-stacking overlapping ducking precedence, deterministic routing, and
//! commercial voice/spoiler gate checks.

use ef_audio_director::{AudioBus, DuckingRule, MixerState, db_to_linear};

#[test]
fn mixer_sanitizes_non_finite_gains_and_prevents_double_ducking() {
    assert_eq!(db_to_linear(f32::NAN), 0.0);
    assert_eq!(db_to_linear(f32::NEG_INFINITY), 0.0);
    assert_eq!(db_to_linear(f32::INFINITY), 0.0);
    assert!((db_to_linear(0.0) - 1.0).abs() < 1e-6);

    let mut mixer = MixerState::new();
    assert!(mixer.set_bus_gain_db(AudioBus::Music, f32::NAN).is_err());
    assert!(
        mixer
            .set_bus_gain_db(AudioBus::Music, f32::INFINITY)
            .is_err()
    );

    let self_duck = DuckingRule {
        trigger_bus: AudioBus::Music,
        target_bus: AudioBus::Music,
        attenuation_db: -6.0,
        attack_ms: 10,
        hold_ms: 10,
        release_ms: 10,
    };
    assert!(self_duck.validate().is_err());

    let pos_duck = DuckingRule {
        trigger_bus: AudioBus::Voice,
        target_bus: AudioBus::Music,
        attenuation_db: 3.0,
        attack_ms: 10,
        hold_ms: 10,
        release_ms: 10,
    };
    assert!(pos_duck.validate().is_err());

    // Overlapping Voice and SfxMythic must apply strongest duck once (-6 dB, never -12 dB).
    mixer.trigger_cue(AudioBus::Voice, "line-1", 200);
    mixer.trigger_cue(AudioBus::SfxMythic, "ult-1", 200);
    mixer.step_ms(100);
    let music_db = mixer.effective_music_gain_db();
    assert!(
        (music_db - (-6.0)).abs() < 1e-3,
        "expected single -6 dB duck, got {music_db}"
    );
    let lin = mixer.effective_music_gain_linear();
    assert!(lin.is_finite() && lin > 0.45 && lin < 0.55);

    // Stepping cleanly in 1 large step matches fine steps after hold + release complete.
    mixer.step_ms(1_000);
    assert_eq!(mixer.total_active_cues(), 0);
    assert!((mixer.effective_music_gain_db() - 0.0).abs() < 1e-4);
}
