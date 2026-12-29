//! G143.12 QA suite for `ef-tabletop-audio-haptics`.
//!
//! Covers haptic pulse duration (`<= 500 ms`) and intensity clamping,
//! reduced-motion/reduced-haptics suppression, cooldown and clock-rollback
//! throttling, bounded SFX polyphony priority stealing, and deterministic
//! showcase digests.

#![forbid(unsafe_code)]

use ef_tabletop_audio_haptics::{
    BPS_SCALE, BoundedSfxPolyphonyPool, HapticDispatchDecision, HapticPulse, HapticThrottleState,
    MAX_HAPTIC_COOLDOWN_MS, MAX_HAPTIC_DURATION_MS, MIN_HAPTIC_COOLDOWN_MS,
    REDUCED_HAPTICS_CEILING_BPS, SfxAllocationDecision, VoicePriority, allocate_sfx_voice_pure,
    clamp_haptic_cooldown_ms_pure, clamp_haptic_pulse_pure, sfx_pool_digest,
    showcase_tabletop_audio_haptics, try_emit_haptic_pulse_pure, voice_priority_rank,
};

#[test]
fn haptic_pulse_clamping_reduced_ceiling_and_cooldown_throttle() {
    let extreme = HapticPulse {
        low_freq_bps: u16::MAX,
        high_freq_bps: u16::MAX,
        duration_ms: 9_999,
    };

    let normal = clamp_haptic_pulse_pure(extreme, false);
    assert_eq!(normal.low_freq_bps, BPS_SCALE);
    assert_eq!(normal.high_freq_bps, BPS_SCALE);
    assert_eq!(normal.duration_ms, MAX_HAPTIC_DURATION_MS);

    let reduced = clamp_haptic_pulse_pure(extreme, true);
    assert_eq!(reduced.low_freq_bps, REDUCED_HAPTICS_CEILING_BPS);
    assert_eq!(reduced.high_freq_bps, REDUCED_HAPTICS_CEILING_BPS);
    assert_eq!(reduced.duration_ms, MAX_HAPTIC_DURATION_MS);

    assert_eq!(clamp_haptic_cooldown_ms_pure(0), MIN_HAPTIC_COOLDOWN_MS);
    assert_eq!(
        clamp_haptic_cooldown_ms_pure(u64::MAX),
        MAX_HAPTIC_COOLDOWN_MS
    );

    // Mute suppresses cleanly without advancing counters.
    let st = HapticThrottleState::new(100);
    let (st_muted, d_muted) = try_emit_haptic_pulse_pure(st, 1_000, extreme, true, true);
    assert_eq!(d_muted, HapticDispatchDecision::SuppressedMuted);
    assert_eq!(st_muted.pulses_emitted, 0);

    // First pulse fires; immediate follow-up throttles; clock rollback fails closed.
    let (st1, d1) = try_emit_haptic_pulse_pure(st, 1_000, extreme, false, true);
    assert!(matches!(d1, HapticDispatchDecision::Emitted { .. }));
    assert_eq!(st1.pulses_emitted, 1);

    let (st2, d2) = try_emit_haptic_pulse_pure(st1, 1_050, extreme, false, true);
    assert!(matches!(
        d2,
        HapticDispatchDecision::ThrottledCooldown { remaining_ms: 50 }
    ));
    assert_eq!(st2.pulses_throttled, 1);

    let (st_back, d_back) = try_emit_haptic_pulse_pure(st2, 900, extreme, false, true);
    assert!(matches!(
        d_back,
        HapticDispatchDecision::ThrottledCooldown { .. }
    ));
    assert_eq!(st_back.pulses_throttled, 2);

    let (st3, d3) = try_emit_haptic_pulse_pure(st_back, 1_100, extreme, false, false);
    assert!(matches!(d3, HapticDispatchDecision::Emitted { .. }));
    assert_eq!(st3.pulses_emitted, 2);
}

#[test]
fn sfx_polyphony_pool_priority_stealing_and_showcase_determinism() {
    let pool = BoundedSfxPolyphonyPool::new(2);
    let (pool, d_a) =
        allocate_sfx_voice_pure(pool, 0, 1, voice_priority_rank(VoicePriority::Low), 100);
    assert!(matches!(d_a, SfxAllocationDecision::Allocated { .. }));
    let (pool, d_b) =
        allocate_sfx_voice_pure(pool, 0, 2, voice_priority_rank(VoicePriority::Normal), 100);
    assert!(matches!(d_b, SfxAllocationDecision::Allocated { .. }));

    // Low priority cannot steal from Normal/Low when pool is full.
    let (pool, low_attempt) =
        allocate_sfx_voice_pure(pool, 10, 3, voice_priority_rank(VoicePriority::Low), 100);
    assert_eq!(low_attempt, SfxAllocationDecision::DroppedCapFull);
    assert_eq!(pool.total_dropped, 1);

    // Critical steals the lowest-priority active slot (voice 1) cleanly.
    let (pool, crit_attempt) = allocate_sfx_voice_pure(
        pool,
        10,
        4,
        voice_priority_rank(VoicePriority::Critical),
        100,
    );
    assert!(matches!(
        crit_attempt,
        SfxAllocationDecision::Stolen {
            voice_id: 4,
            evicted_voice_id: 1,
            ..
        }
    ));
    assert_eq!(pool.total_stolen, 1);
    assert_eq!(sfx_pool_digest(&pool), sfx_pool_digest(&pool));

    let show_a = showcase_tabletop_audio_haptics();
    let show_b = showcase_tabletop_audio_haptics();
    assert_eq!(show_a.digest_fnv1a64, show_b.digest_fnv1a64);
}
