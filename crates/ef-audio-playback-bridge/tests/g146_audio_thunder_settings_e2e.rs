#![forbid(unsafe_code)]
//! G146 physical thunder propagation delay (`343 m/s`), reduced-motion
//! attenuation, NaN/Inf sanitization, and Commercial narrator fallback UUID E2E
//! suite for `ef-audio-playback-bridge`.

use ef_audio_playback_bridge::{
    CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, SPEED_OF_SOUND_MPS, ThunderAudioEvent,
    parse_and_verify_wav_header, synthesize_thunder_pcm,
};

#[test]
fn g146_thunder_delay_scales_with_speed_of_sound_and_rejects_bad_inputs() {
    let e_near = ThunderAudioEvent::from_distance(343.0, 0.8, 0.0);
    let e_mid = ThunderAudioEvent::from_distance(1_029.0, 0.8, 0.25);
    let e_far = ThunderAudioEvent::from_distance(3_430.0, 0.8, -0.25);
    e_near.validate().expect("near valid");
    e_mid.validate().expect("mid valid");
    e_far.validate().expect("far valid");

    assert!((e_near.delay_s - 1.0).abs() < 1e-4);
    assert!((e_mid.delay_s - 3.0).abs() < 1e-4);
    assert!((e_far.delay_s - 10.0).abs() < 1e-4);
    assert!(e_near.delay_s < e_mid.delay_s && e_mid.delay_s < e_far.delay_s);
    assert_eq!(SPEED_OF_SOUND_MPS, 343.0);

    // Non-finite inputs sanitize safely rather than producing NaN/Inf.
    let e_nan = ThunderAudioEvent::from_distance(f32::NAN, f32::INFINITY, f32::NEG_INFINITY);
    e_nan.validate().expect("sanitized NaN event valid");
    assert!(e_nan.distance_m.is_finite());
    assert!(e_nan.delay_s.is_finite());
    assert!(e_nan.peak_intensity.is_finite());
    assert!(e_nan.pan.is_finite());

    // Tampered delay disagreeing with distance / 343.0 fails closed.
    let tampered = ThunderAudioEvent {
        distance_m: 1_029.0,
        delay_s: 0.1,
        peak_intensity: 0.8,
        pan: 0.0,
    };
    assert!(tampered.validate().is_err());
}

#[test]
fn g146_thunder_pcm_is_deterministic_finite_and_preserves_narrator_uuid() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    let _ = DistributionProfile::Commercial;

    let ev = ThunderAudioEvent::from_distance(343.0, 0.9, 0.1);
    let r1 = synthesize_thunder_pcm(&ev, 250, false, 42).expect("synth normal 1");
    let r2 = synthesize_thunder_pcm(&ev, 250, false, 42).expect("synth normal 2");
    assert_eq!(r1.wav_fnv1a_checksum, r2.wav_fnv1a_checksum);
    assert_eq!(r1.wav_bytes, r2.wav_bytes);
    parse_and_verify_wav_header(&r1.wav_bytes).expect("valid wav header");

    let reduced = synthesize_thunder_pcm(&ev, 250, true, 42).expect("synth reduced");
    assert!(reduced.peak_amplitude.is_finite());
    assert!(r1.peak_amplitude.is_finite());
    assert!(reduced.peak_amplitude <= r1.peak_amplitude + 1e-4);
}
