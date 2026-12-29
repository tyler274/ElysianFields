#![forbid(unsafe_code)]
//! G144.6 QA suite for `ef-tabletop-audio-haptics`: reduced-haptics ceiling and
//! duration clamping, mute/intensity precedence, cooldown and clock-rollback
//! throttling, and bounded SFX polyphony with strict priority stealing.

use ef_tabletop_audio_haptics::{
    AccessibilityConfig, BoundedSfxPolyphonyPool, HapticDispatchDecision, HapticPulse,
    HapticThrottleState, MAX_HAPTIC_COOLDOWN_MS, MAX_HAPTIC_DURATION_MS, MAX_SFX_POLYPHONY_CAP,
    MIN_HAPTIC_COOLDOWN_MS, REDUCED_HAPTICS_CEILING_BPS, SfxAllocationDecision, TabletopAudioEvent,
    VoicePriority, allocate_sfx_voice_pure, clamp_haptic_cooldown_ms_pure, clamp_haptic_pulse_pure,
    compute_haptic_pulse, sfx_pool_digest, try_emit_haptic_pulse_pure, voice_priority_rank,
};

#[test]
fn haptics_respect_mute_zero_intensity_and_reduced_haptics_ceiling() {
    let heavy_events = [
        TabletopAudioEvent::CombatImpact {
            damage: 999,
            trample: true,
            lethal: true,
        },
        TabletopAudioEvent::BoardWipeShockwave,
        TabletopAudioEvent::BossPhaseTransition {
            boss_id: "titan".to_owned(),
            phase_index: 9,
            ost_stem: "boss_phase_2".to_owned(),
        },
        TabletopAudioEvent::RaccoonBetrayalSiren,
    ];

    let muted = AccessibilityConfig {
        muted: true,
        reduced_haptics: false,
        haptic_intensity_bps: 10_000,
        ..Default::default()
    };
    let zero_intensity = AccessibilityConfig {
        muted: false,
        reduced_haptics: false,
        haptic_intensity_bps: 0,
        ..Default::default()
    };
    let reduced_extreme = AccessibilityConfig {
        muted: false,
        reduced_haptics: true,
        haptic_intensity_bps: u16::MAX,
        ..Default::default()
    };

    for event in &heavy_events {
        assert_eq!(compute_haptic_pulse(event, &muted), None);
        assert_eq!(compute_haptic_pulse(event, &zero_intensity), None);
        let pulse = compute_haptic_pulse(event, &reduced_extreme).expect("pulse emitted");
        assert!(pulse.low_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
        assert!(pulse.high_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
        assert!(pulse.duration_ms <= MAX_HAPTIC_DURATION_MS);
    }

    let raw_over = HapticPulse {
        low_freq_bps: u16::MAX,
        high_freq_bps: u16::MAX,
        duration_ms: 99_999,
    };
    let clamped = clamp_haptic_pulse_pure(raw_over, true);
    assert_eq!(clamped.low_freq_bps, REDUCED_HAPTICS_CEILING_BPS);
    assert_eq!(clamped.high_freq_bps, REDUCED_HAPTICS_CEILING_BPS);
    assert_eq!(clamped.duration_ms, MAX_HAPTIC_DURATION_MS);
}

#[test]
fn haptic_throttle_enforces_cooldown_and_clock_rollback_fail_closed() {
    assert_eq!(clamp_haptic_cooldown_ms_pure(0), MIN_HAPTIC_COOLDOWN_MS);
    assert_eq!(
        clamp_haptic_cooldown_ms_pure(u64::MAX),
        MAX_HAPTIC_COOLDOWN_MS
    );

    let raw = HapticPulse {
        low_freq_bps: 6_000,
        high_freq_bps: 6_000,
        duration_ms: 200,
    };
    let st0 = HapticThrottleState::new(100);
    let (st1, d1) = try_emit_haptic_pulse_pure(st0, 500, raw, false, true);
    assert!(matches!(d1, HapticDispatchDecision::Emitted { .. }));

    // Too soon -> throttled.
    let (st2, d2) = try_emit_haptic_pulse_pure(st1, 550, raw, false, true);
    assert!(matches!(
        d2,
        HapticDispatchDecision::ThrottledCooldown { remaining_ms: 50 }
    ));

    // Clock rollback -> throttled fail-closed.
    let (st3, d3) = try_emit_haptic_pulse_pure(st2, 400, raw, false, true);
    assert!(matches!(
        d3,
        HapticDispatchDecision::ThrottledCooldown { remaining_ms: 100 }
    ));

    // Mute override takes precedence.
    let (st4, d4) = try_emit_haptic_pulse_pure(st3, 700, raw, true, false);
    assert!(matches!(d4, HapticDispatchDecision::SuppressedMuted));

    // After cooldown expires -> emits cleanly.
    let (st5, d5) = try_emit_haptic_pulse_pure(st4, 700, raw, false, true);
    assert!(matches!(d5, HapticDispatchDecision::Emitted { .. }));
    assert_eq!(st5.pulses_emitted, 2);
    assert_eq!(st5.pulses_throttled, 2);
}

#[test]
fn sfx_polyphony_pool_enforces_cap_expiry_and_strict_priority_stealing() {
    assert_eq!(BoundedSfxPolyphonyPool::new(0).cap, 1);
    assert_eq!(BoundedSfxPolyphonyPool::new(999).cap, MAX_SFX_POLYPHONY_CAP);

    let low = voice_priority_rank(VoicePriority::Low);
    let normal = voice_priority_rank(VoicePriority::Normal);
    let critical = voice_priority_rank(VoicePriority::Critical);

    let pool0 = BoundedSfxPolyphonyPool::new(2);
    let (pool1, d1) = allocate_sfx_voice_pure(pool0, 100, 1, low, 500);
    let (pool2, d2) = allocate_sfx_voice_pure(pool1, 100, 2, normal, 500);
    assert!(matches!(d1, SfxAllocationDecision::Allocated { .. }));
    assert!(matches!(d2, SfxAllocationDecision::Allocated { .. }));

    // Equal or lower priority drops when saturated.
    let (pool3, d3) = allocate_sfx_voice_pure(pool2, 200, 3, low, 500);
    assert_eq!(d3, SfxAllocationDecision::DroppedCapFull);
    assert_eq!(pool3.active_count, 2);

    // Strictly higher priority steals lowest-priority slot (voice 1).
    let (pool4, d4) = allocate_sfx_voice_pure(pool3, 200, 4, critical, 500);
    assert!(matches!(
        d4,
        SfxAllocationDecision::Stolen {
            evicted_voice_id: 1,
            ..
        }
    ));
    assert_eq!(pool4.active_count, 2);

    // After voice 2 expires at t=600, a new low-priority voice allocates cleanly without stealing.
    let (pool5, d5) = allocate_sfx_voice_pure(pool4, 650, 5, low, 300);
    assert!(matches!(
        d5,
        SfxAllocationDecision::Allocated { voice_id: 5, .. }
    ));
    assert_eq!(pool5.active_count, 2);
    assert_eq!(sfx_pool_digest(&pool5), sfx_pool_digest(&pool5));
    assert_ne!(sfx_pool_digest(&pool5), sfx_pool_digest(&pool4));
}
