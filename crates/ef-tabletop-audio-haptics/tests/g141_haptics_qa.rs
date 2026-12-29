//! G141 integration QA tests for `ef-tabletop-audio-haptics` covering raw vs
//! clamped haptic duration/intensity bounds, ducking envelope step invariance,
//! director JSON tamper/size rejection, and deterministic digest sensitivity.

#![forbid(unsafe_code)]

use ef_tabletop_audio_haptics::{
    AccessibilityConfig, AudioHapticsError, BPS_SCALE, BoundedSfxPolyphonyPool, DirectorConfig,
    MAX_DIRECTOR_JSON_BYTES, MAX_HAPTIC_DURATION_MS, REDUCED_HAPTICS_CEILING_BPS,
    SfxAllocationDecision, TabletopAudioEvent, TabletopAudioHapticsDirector, VoicePriority,
    allocate_sfx_voice_pure, clamp_haptic_pulse_pure, compute_haptic_pulse,
    showcase_tabletop_audio_haptics_json, voice_priority_rank,
};

#[test]
fn compute_haptic_pulse_duration_overflow_and_clamped_ceiling_behavior() {
    let normal = AccessibilityConfig::default();
    let reduced = AccessibilityConfig {
        reduced_haptics: true,
        ..AccessibilityConfig::default()
    };

    // Hover/flick emit zero haptics.
    assert!(compute_haptic_pulse(&TabletopAudioEvent::CardHoverRustle, &normal).is_none());
    assert!(compute_haptic_pulse(&TabletopAudioEvent::HandFanFlick, &normal).is_none());

    // Zero haptic intensity suppresses pulses even when unmuted.
    let zero_intensity = AccessibilityConfig {
        haptic_intensity_bps: 0,
        ..AccessibilityConfig::default()
    };
    assert!(
        compute_haptic_pulse(&TabletopAudioEvent::BoardWipeShockwave, &zero_intensity).is_none()
    );

    // Extreme lethal trample combat impact is now clamped directly to MAX_HAPTIC_DURATION_MS (500 ms).
    let lethal = TabletopAudioEvent::CombatImpact {
        damage: u32::MAX,
        trample: true,
        lethal: true,
    };
    let raw_lethal = compute_haptic_pulse(&lethal, &normal).expect("raw lethal pulse");
    assert_eq!(raw_lethal.low_freq_bps, BPS_SCALE);
    assert_eq!(raw_lethal.high_freq_bps, 9_500);
    assert_eq!(raw_lethal.duration_ms, MAX_HAPTIC_DURATION_MS);
    let clamped_lethal = clamp_haptic_pulse_pure(raw_lethal, false);
    assert_eq!(clamped_lethal.duration_ms, MAX_HAPTIC_DURATION_MS);

    let reduced_lethal = compute_haptic_pulse(&lethal, &reduced).expect("reduced lethal pulse");
    assert!(reduced_lethal.low_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
    assert!(reduced_lethal.high_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
    assert!(reduced_lethal.duration_ms >= 15);
    assert!(reduced_lethal.duration_ms <= MAX_HAPTIC_DURATION_MS);

    // Phase 4+ boss transition is also clamped directly to MAX_HAPTIC_DURATION_MS (500 ms).
    let boss = TabletopAudioEvent::BossPhaseTransition {
        boss_id: "boss_phase_max".to_owned(),
        phase_index: u8::MAX,
        ost_stem: "ost_boss_climax".to_owned(),
    };
    let raw_boss = compute_haptic_pulse(&boss, &normal).expect("raw boss pulse");
    assert_eq!(raw_boss.duration_ms, MAX_HAPTIC_DURATION_MS);
    assert_eq!(
        clamp_haptic_pulse_pure(raw_boss, false).duration_ms,
        MAX_HAPTIC_DURATION_MS
    );
}

#[test]
fn sfx_pool_tie_break_evicts_oldest_expiry_and_director_rejects_bad_json() {
    let low = voice_priority_rank(VoicePriority::Low);
    let high = voice_priority_rank(VoicePriority::High);

    let p0 = BoundedSfxPolyphonyPool::new(2);
    let (p1, _) = allocate_sfx_voice_pure(p0, 100, 1, low, 300); // ends 400
    let (p2, _) = allocate_sfx_voice_pure(p1, 100, 2, low, 150); // ends 250 (earlier)
    let (p3, dec) = allocate_sfx_voice_pure(p2, 100, 3, high, 200);
    assert!(matches!(
        dec,
        SfxAllocationDecision::Stolen {
            evicted_voice_id: 2,
            evicted_priority,
            ..
        } if evicted_priority == low
    ));
    assert_eq!(p3.active_count, 2);

    // Duration overflow at far-future timestamp expires prior voices and saturates ends_ms safely.
    let (p4, dec_sat) = allocate_sfx_voice_pure(p3, u64::MAX - 5, 4, high, u32::MAX);
    assert!(matches!(
        dec_sat,
        SfxAllocationDecision::Allocated {
            slot: 0,
            voice_id: 4
        }
    ));
    assert_eq!(p4.active_count, 1);
    assert_eq!(p4.slots[0].ends_ms, u64::MAX);

    let oversized = "x".repeat(MAX_DIRECTOR_JSON_BYTES + 1);
    assert!(matches!(
        TabletopAudioHapticsDirector::from_json(&oversized),
        Err(AudioHapticsError::Serialization(_))
    ));
    assert!(matches!(
        TabletopAudioHapticsDirector::from_json("{not valid json"),
        Err(AudioHapticsError::Serialization(_))
    ));
}

#[test]
fn director_ducking_recovery_ost_crossfade_and_digest_sensitivity() {
    let cfg = DirectorConfig {
        duck_attack_ms: 0,
        duck_release_ms: 500,
        ost_crossfade_ms: 1_000,
        ..DirectorConfig::default()
    };
    let mut d = TabletopAudioHapticsDirector::new(cfg).expect("director");
    let d0 = d.digest_fnv1a64();

    let rep = d
        .trigger(
            100,
            &TabletopAudioEvent::BossPhaseTransition {
                boss_id: "warden".to_owned(),
                phase_index: 2,
                ost_stem: "warden_phase2".to_owned(),
            },
        )
        .expect("trigger boss transition");
    assert!(rep.bgm_duck_bps < BPS_SCALE);
    assert_eq!(d.active_ost_stem(), Some("warden_phase2"));
    assert_ne!(d.digest_fnv1a64(), d0);

    d.advance_to(600).expect("mid crossfade");
    let cf = d.ost_crossfade().expect("crossfade active");
    assert_eq!(cf.progress_bps, 5_000);

    d.advance_to(1_100).expect("crossfade complete");
    assert_eq!(d.ost_crossfade().expect("cf").progress_bps, BPS_SCALE);

    // After hold (2_200 ms -> 2_300 ms) + release (500 ms -> 2_800 ms), BGM recovers to 10_000.
    d.advance_to(2_800).expect("duck release complete");
    assert_eq!(d.bgm_duck_bps(), BPS_SCALE);

    let json_a = showcase_tabletop_audio_haptics_json();
    let json_b = showcase_tabletop_audio_haptics_json();
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);
}
