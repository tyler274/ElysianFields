//! Integration tests for haptic pulse bounds, cooldown throttling, and SFX
//! polyphony voice cap with strict priority stealing.

use ef_tabletop_audio_haptics::{
    BPS_SCALE, BoundedSfxPolyphonyPool, HapticDispatchDecision, HapticPulse, HapticThrottleState,
    MAX_HAPTIC_COOLDOWN_MS, MAX_HAPTIC_DURATION_MS, MAX_SFX_POLYPHONY_CAP, MIN_HAPTIC_COOLDOWN_MS,
    REDUCED_HAPTICS_CEILING_BPS, SfxAllocationDecision, VoicePriority, allocate_sfx_voice_pure,
    clamp_haptic_cooldown_ms_pure, clamp_haptic_pulse_pure, sfx_pool_digest,
    try_emit_haptic_pulse_pure, voice_priority_rank,
};

#[test]
fn haptic_pulse_clamping_cooldown_and_mute_enforced() {
    assert_eq!(clamp_haptic_cooldown_ms_pure(0), MIN_HAPTIC_COOLDOWN_MS);
    assert_eq!(
        clamp_haptic_cooldown_ms_pure(u64::MAX),
        MAX_HAPTIC_COOLDOWN_MS
    );

    let extreme = HapticPulse {
        low_freq_bps: u16::MAX,
        high_freq_bps: u16::MAX,
        duration_ms: u32::MAX,
    };
    let std_pulse = clamp_haptic_pulse_pure(extreme, false);
    assert_eq!(std_pulse.low_freq_bps, BPS_SCALE);
    assert_eq!(std_pulse.high_freq_bps, BPS_SCALE);
    assert_eq!(std_pulse.duration_ms, MAX_HAPTIC_DURATION_MS);

    let reduced = clamp_haptic_pulse_pure(extreme, true);
    assert_eq!(reduced.low_freq_bps, REDUCED_HAPTICS_CEILING_BPS);
    assert_eq!(reduced.high_freq_bps, REDUCED_HAPTICS_CEILING_BPS);
    assert_eq!(reduced.duration_ms, MAX_HAPTIC_DURATION_MS);

    let st0 = HapticThrottleState::new(200);
    let (st_muted, dec_muted) = try_emit_haptic_pulse_pure(st0, 1_000, extreme, true, true);
    assert_eq!(dec_muted, HapticDispatchDecision::SuppressedMuted);
    assert_eq!(st_muted.pulses_emitted, 0);

    let (st1, dec1) = try_emit_haptic_pulse_pure(st_muted, 1_000, extreme, false, true);
    assert!(matches!(
        dec1,
        HapticDispatchDecision::Emitted { pulse }
            if pulse.low_freq_bps == REDUCED_HAPTICS_CEILING_BPS
                && pulse.duration_ms == MAX_HAPTIC_DURATION_MS
    ));

    // Too soon -> throttled with exact remaining cooldown.
    let (st2, dec2) = try_emit_haptic_pulse_pure(st1, 1_050, extreme, false, false);
    assert_eq!(
        dec2,
        HapticDispatchDecision::ThrottledCooldown { remaining_ms: 150 }
    );
    assert_eq!(st2.pulses_throttled, 1);

    // Clock rollback fails closed too.
    let (st3, dec3) = try_emit_haptic_pulse_pure(st2, 900, extreme, false, false);
    assert_eq!(
        dec3,
        HapticDispatchDecision::ThrottledCooldown { remaining_ms: 200 }
    );
    assert_eq!(st3.pulses_throttled, 2);

    // After cooldown elapses, pulse emits cleanly.
    let (st4, dec4) = try_emit_haptic_pulse_pure(st3, 1_200, extreme, false, false);
    assert!(matches!(dec4, HapticDispatchDecision::Emitted { .. }));
    assert_eq!(st4.pulses_emitted, 2);
}

#[test]
fn sfx_polyphony_cap_steals_only_strictly_lower_priority_and_expires() {
    assert_eq!(BoundedSfxPolyphonyPool::new(0).cap, 1);
    assert_eq!(BoundedSfxPolyphonyPool::new(999).cap, MAX_SFX_POLYPHONY_CAP);

    let p_low = voice_priority_rank(VoicePriority::Low);
    let p_norm = voice_priority_rank(VoicePriority::Normal);
    let p_crit = voice_priority_rank(VoicePriority::Critical);
    assert!(p_low < p_norm && p_norm < p_crit);

    let pool0 = BoundedSfxPolyphonyPool::new(2);
    let (pool1, d1) = allocate_sfx_voice_pure(pool0, 100, 10, p_low, 500);
    let (pool2, d2) = allocate_sfx_voice_pure(pool1, 100, 20, p_norm, 500);
    assert!(matches!(d1, SfxAllocationDecision::Allocated { .. }));
    assert!(matches!(d2, SfxAllocationDecision::Allocated { .. }));
    assert_eq!(pool2.active_count, 2);

    // Equal-or-lower priority dropped when pool saturated.
    let (pool3, d3) = allocate_sfx_voice_pure(pool2, 150, 30, p_low, 500);
    assert_eq!(d3, SfxAllocationDecision::DroppedCapFull);
    assert_eq!(pool3.active_count, 2);
    assert_eq!(pool3.total_dropped, 1);

    // Higher priority steals the strictly lowest-priority active voice (id 10).
    let (pool4, d4) = allocate_sfx_voice_pure(pool3, 150, 40, p_crit, 300);
    assert!(matches!(
        d4,
        SfxAllocationDecision::Stolen {
            evicted_voice_id: 10,
            evicted_priority,
            ..
        } if evicted_priority == p_low
    ));
    assert_eq!(pool4.active_count, 2);
    assert_eq!(pool4.total_stolen, 1);
    assert_ne!(sfx_pool_digest(&pool2), sfx_pool_digest(&pool4));

    // After voices expire at t = 700, new allocation fits without stealing.
    let (pool5, d5) = allocate_sfx_voice_pure(pool4, 700, 50, p_low, 200);
    assert!(matches!(d5, SfxAllocationDecision::Allocated { .. }));
    assert_eq!(pool5.active_count, 1);
}
