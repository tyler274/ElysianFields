//! Integration QA tests for haptic impulse clamping, cooldown rate-limiting,
//! SFX polyphony priority stealing, skip/fast-forward suppression, and deterministic digests.

#![forbid(unsafe_code)]

use ef_tabletop_audio_haptics::{
    AccessibilityConfig, AudioHapticsError, AutoPassTickThrottle, BPS_SCALE,
    BoundedSfxPolyphonyPool, DirectorConfig, FastForwardCueDecision, HapticDispatchDecision,
    HapticPulse, HapticThrottleState, MAX_HAPTIC_COOLDOWN_MS, MAX_HAPTIC_DURATION_MS,
    MAX_SFX_POLYPHONY_CAP, MAX_THUNDER_DISTANCE_M, MIN_HAPTIC_COOLDOWN_MS,
    REDUCED_HAPTICS_CEILING_BPS, SfxAllocationDecision, SpatialAudioProfile, TabletopAudioEvent,
    TabletopAudioHapticsDirector, VoicePriority, allocate_sfx_voice_pure,
    clamp_haptic_cooldown_ms_pure, clamp_haptic_pulse_pure, compute_haptic_pulse,
    compute_thunder_delay_ms, pan_for_profile, sfx_pool_digest, showcase_tabletop_audio_haptics,
    try_emit_haptic_pulse_pure, validate_config, voice_priority_rank,
};

#[test]
fn haptic_pulse_clamping_reduced_ceiling_and_cooldown_throttle() {
    let extreme = HapticPulse {
        low_freq_bps: u16::MAX,
        high_freq_bps: u16::MAX,
        duration_ms: u32::MAX,
    };
    let full = clamp_haptic_pulse_pure(extreme, false);
    assert_eq!(full.low_freq_bps, BPS_SCALE);
    assert_eq!(full.high_freq_bps, BPS_SCALE);
    assert_eq!(full.duration_ms, MAX_HAPTIC_DURATION_MS);

    let reduced = clamp_haptic_pulse_pure(extreme, true);
    assert_eq!(reduced.low_freq_bps, REDUCED_HAPTICS_CEILING_BPS);
    assert_eq!(reduced.high_freq_bps, REDUCED_HAPTICS_CEILING_BPS);
    assert_eq!(reduced.duration_ms, MAX_HAPTIC_DURATION_MS);

    assert_eq!(clamp_haptic_cooldown_ms_pure(0), MIN_HAPTIC_COOLDOWN_MS);
    assert_eq!(
        clamp_haptic_cooldown_ms_pure(u64::MAX),
        MAX_HAPTIC_COOLDOWN_MS
    );

    let st0 = HapticThrottleState::new(100);
    let (st_muted, dec_muted) = try_emit_haptic_pulse_pure(st0, 0, extreme, true, false);
    assert_eq!(dec_muted, HapticDispatchDecision::SuppressedMuted);
    assert_eq!(st_muted.pulses_emitted, 0);

    let (st1, dec1) = try_emit_haptic_pulse_pure(st0, 1_000, extreme, false, true);
    assert!(matches!(
        dec1,
        HapticDispatchDecision::Emitted { pulse }
            if pulse.low_freq_bps == REDUCED_HAPTICS_CEILING_BPS
                && pulse.high_freq_bps == REDUCED_HAPTICS_CEILING_BPS
                && pulse.duration_ms == MAX_HAPTIC_DURATION_MS
    ));

    // Cooldown window blocks rapid follow-up and clock rollback fails closed.
    let (st2, dec2) = try_emit_haptic_pulse_pure(st1, 1_050, extreme, false, false);
    assert_eq!(
        dec2,
        HapticDispatchDecision::ThrottledCooldown { remaining_ms: 50 }
    );
    let (st3, dec3) = try_emit_haptic_pulse_pure(st2, 900, extreme, false, false);
    assert_eq!(
        dec3,
        HapticDispatchDecision::ThrottledCooldown { remaining_ms: 100 }
    );
    let (st4, dec4) = try_emit_haptic_pulse_pure(st3, 1_100, extreme, false, false);
    assert!(matches!(dec4, HapticDispatchDecision::Emitted { .. }));
    assert_eq!(st4.pulses_emitted, 2);
    assert_eq!(st4.pulses_throttled, 2);

    // compute_haptic_pulse respects muted and reduced_haptics accessibility flags.
    let impact = TabletopAudioEvent::CombatImpact {
        damage: 12,
        trample: true,
        lethal: true,
    };
    let muted_cfg = AccessibilityConfig {
        muted: true,
        ..AccessibilityConfig::default()
    };
    assert!(compute_haptic_pulse(&impact, &muted_cfg).is_none());
    let reduced_cfg = AccessibilityConfig {
        reduced_haptics: true,
        ..AccessibilityConfig::default()
    };
    let pulse = compute_haptic_pulse(&impact, &reduced_cfg).expect("reduced pulse");
    assert!(pulse.low_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
    assert!(pulse.high_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
}

#[test]
fn sfx_polyphony_pool_bounds_priority_stealing_and_expiry() {
    assert_eq!(BoundedSfxPolyphonyPool::new(0).cap, 1);
    assert_eq!(BoundedSfxPolyphonyPool::new(999).cap, MAX_SFX_POLYPHONY_CAP);

    let low = voice_priority_rank(VoicePriority::Low);
    let normal = voice_priority_rank(VoicePriority::Normal);
    let crit = voice_priority_rank(VoicePriority::Critical);
    assert!(low < normal && normal < crit);

    let p0 = BoundedSfxPolyphonyPool::new(2);
    let (p1, d1) = allocate_sfx_voice_pure(p0, 100, 10, low, 200);
    let (p2, d2) = allocate_sfx_voice_pure(p1, 100, 11, normal, 200);
    assert!(matches!(d1, SfxAllocationDecision::Allocated { .. }));
    assert!(matches!(d2, SfxAllocationDecision::Allocated { .. }));
    assert_eq!(p2.active_count, 2);

    // Equal priority drops cleanly when saturated.
    let (p3, d3) = allocate_sfx_voice_pure(p2, 100, 12, low, 200);
    assert_eq!(d3, SfxAllocationDecision::DroppedCapFull);
    assert_eq!(p3.active_count, 2);

    // Strictly higher priority steals the lowest-priority slot.
    let (p4, d4) = allocate_sfx_voice_pure(p3, 100, 13, crit, 200);
    assert!(matches!(
        d4,
        SfxAllocationDecision::Stolen {
            evicted_voice_id: 10,
            evicted_priority,
            ..
        } if evicted_priority == low
    ));
    assert_eq!(p4.active_count, 2);

    // Once expired, slots are reclaimed as fresh allocations.
    let (p5, d5) = allocate_sfx_voice_pure(p4, 400, 14, low, 100);
    assert!(matches!(d5, SfxAllocationDecision::Allocated { .. }));
    assert_eq!(p5.active_count, 1);
    assert_eq!(p5.total_allocated + p5.total_stolen + p5.total_dropped, 5);
    assert_eq!(sfx_pool_digest(&p5), sfx_pool_digest(&p5));
}

#[test]
fn skip_accessibility_autopass_throttle_and_thunder_delay_invariants() {
    let mut throttle = AutoPassTickThrottle::new(250);
    assert_eq!(
        throttle.evaluate_tick(100, true, false),
        FastForwardCueDecision::SuppressSkippedPhase
    );
    assert_eq!(
        throttle.evaluate_tick(120, false, false),
        FastForwardCueDecision::Emit {
            gain_scale_bps: 7_500
        }
    );
    assert_eq!(
        throttle.evaluate_tick(200, false, false),
        FastForwardCueDecision::SuppressCooldown
    );
    // Critical interrupt bypasses both skip suppression and cooldown immediately.
    assert_eq!(
        throttle.evaluate_tick(210, true, true),
        FastForwardCueDecision::Emit {
            gain_scale_bps: BPS_SCALE
        }
    );
    assert_eq!(throttle.suppressed_count, 2);

    // Acoustic thunder delay is monotonic and clamped at MAX_THUNDER_DISTANCE_M.
    assert_eq!(compute_thunder_delay_ms(0), 0);
    let d343 = compute_thunder_delay_ms(343);
    let d1000 = compute_thunder_delay_ms(1_000);
    let dmax = compute_thunder_delay_ms(MAX_THUNDER_DISTANCE_M);
    assert_eq!(d343, 1_000);
    assert!(d343 < d1000 && d1000 < dmax);
    assert_eq!(compute_thunder_delay_ms(u32::MAX), dmax);

    for profile in [
        SpatialAudioProfile::HeadphoneBinauralHrtf,
        SpatialAudioProfile::StereoSpeakers,
        SpatialAudioProfile::MonoAccessible,
    ] {
        for az in [-10_000i16, 0, 10_000] {
            let (l, r) = pan_for_profile(az, profile);
            assert!(l <= BPS_SCALE && r <= BPS_SCALE);
        }
        assert!(profile.as_str().is_ascii());
    }
}

#[test]
fn director_deterministic_digest_json_roundtrip_and_time_regression() {
    let bad_voices = DirectorConfig {
        max_simultaneous_voices: 0,
        ..DirectorConfig::default()
    };
    assert_eq!(
        validate_config(&bad_voices),
        Err(AudioHapticsError::ZeroMaxVoices)
    );
    let bad_fade = DirectorConfig {
        ost_crossfade_ms: 0,
        ..DirectorConfig::default()
    };
    assert!(matches!(
        validate_config(&bad_fade),
        Err(AudioHapticsError::InvalidCrossfadeDuration { .. })
    ));
    let bad_duck = DirectorConfig {
        commander_duck_bps: BPS_SCALE + 1,
        ..DirectorConfig::default()
    };
    assert!(matches!(
        validate_config(&bad_duck),
        Err(AudioHapticsError::InvalidBasisPoints { .. })
    ));

    let events = [
        (0u64, TabletopAudioEvent::TurnStartChime),
        (
            120,
            TabletopAudioEvent::SpellCastWhoosh {
                mv: 3,
                instant: true,
            },
        ),
        (
            400,
            TabletopAudioEvent::CombatImpact {
                damage: 8,
                trample: false,
                lethal: false,
            },
        ),
    ];

    let mut d1 = TabletopAudioHapticsDirector::new(DirectorConfig::default()).expect("d1");
    let mut d2 = TabletopAudioHapticsDirector::new(DirectorConfig::default()).expect("d2");
    for (ts, ev) in &events {
        let r1 = d1.trigger(*ts, ev).expect("d1 trigger");
        let r2 = d2.trigger(*ts, ev).expect("d2 trigger");
        assert_eq!(r1, r2);
    }
    assert_eq!(d1.digest_fnv1a64(), d2.digest_fnv1a64());
    assert_eq!(d1.snapshot(), d2.snapshot());

    // Time regression fails closed.
    assert!(matches!(
        d1.advance_to(399),
        Err(AudioHapticsError::TimeRegression { .. })
    ));

    let json = d1.to_json().expect("serialize");
    let restored = TabletopAudioHapticsDirector::from_json(&json).expect("deserialize");
    assert_eq!(restored.digest_fnv1a64(), d1.digest_fnv1a64());

    let s1 = showcase_tabletop_audio_haptics();
    let s2 = showcase_tabletop_audio_haptics();
    assert_eq!(s1, s2);
    assert_eq!(s1.digest_fnv1a64, s2.digest_fnv1a64);
}
