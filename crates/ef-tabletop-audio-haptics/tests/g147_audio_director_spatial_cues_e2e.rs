//! G147.16 E2E tests for `ef-tabletop-audio-haptics`:
//! - `343 m/s` distance-delayed thunder audio/haptic cues & monotonic attenuation
//! - Haptic pulse intensity/duration hard caps, reduced-haptics ceiling, mute suppression
//! - Spatial output profiles (`HeadphoneBinauralHrtf`, `StereoSpeakers`, `MonoAccessible`)
//! - Auto-pass fast-forward tick throttling & SFX polyphony cap with strict stealing

#![forbid(unsafe_code)]

use ef_tabletop_audio_haptics::{
    AccessibilityConfig, AutoPassTickThrottle, BPS_SCALE, BoundedSfxPolyphonyPool,
    FastForwardCueDecision, HapticDispatchDecision, HapticPulse, HapticThrottleState,
    LapidaryCueTier, MAX_HAPTIC_DURATION_MS, MAX_THUNDER_DISTANCE_M, REDUCED_HAPTICS_CEILING_BPS,
    SfxAllocationDecision, SpatialAudioProfile, TabletopAudioEvent, WeatherLapidaryCueBundle,
    allocate_sfx_voice_pure, build_lapidary_reveal_cue, build_thunder_cue, clamp_haptic_bps,
    clamp_haptic_pulse_pure, compute_haptic_pulse, compute_thunder_delay_ms, pan_for_profile,
    try_emit_haptic_pulse_pure,
};

#[test]
fn thunder_delay_haptic_caps_and_spatial_panning_hold_across_profiles() {
    assert_eq!(compute_thunder_delay_ms(0), 0);
    assert_eq!(compute_thunder_delay_ms(343), 1_000);
    assert_eq!(compute_thunder_delay_ms(686), 2_000);
    assert_eq!(
        compute_thunder_delay_ms(u32::MAX),
        compute_thunder_delay_ms(MAX_THUNDER_DISTANCE_M)
    );

    let near = build_thunder_cue(
        85,
        BPS_SCALE,
        0,
        SpatialAudioProfile::HeadphoneBinauralHrtf,
        false,
    );
    let far = build_thunder_cue(
        2_000,
        BPS_SCALE,
        6_000,
        SpatialAudioProfile::StereoSpeakers,
        true,
    );
    assert!(near.arrival_delay_ms < far.arrival_delay_ms);
    assert!(near.audio_gain_bps >= far.audio_gain_bps);
    assert!(near.lowpass_cutoff_hz >= far.lowpass_cutoff_hz);
    assert!(far.haptic_amplitude_bps <= REDUCED_HAPTICS_CEILING_BPS);
    assert!(far.haptic_amplitude_bps <= BPS_SCALE);

    // Extreme raw haptic values clamp cleanly with reduced ceiling honored.
    assert_eq!(clamp_haptic_bps(u16::MAX, false), BPS_SCALE);
    assert_eq!(
        clamp_haptic_bps(u16::MAX, true),
        REDUCED_HAPTICS_CEILING_BPS
    );

    let raw = HapticPulse {
        low_freq_bps: u16::MAX,
        high_freq_bps: u16::MAX,
        duration_ms: u32::MAX,
    };
    let clamped_normal = clamp_haptic_pulse_pure(raw, false);
    let clamped_reduced = clamp_haptic_pulse_pure(raw, true);
    assert_eq!(clamped_normal.duration_ms, MAX_HAPTIC_DURATION_MS);
    assert!(clamped_reduced.low_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
    assert!(clamped_reduced.high_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);

    // Spatial panning produces stereo contrast on headphones and exact center on mono.
    let (hl, hr) = pan_for_profile(-10_000, SpatialAudioProfile::HeadphoneBinauralHrtf);
    assert!(hl > hr);
    let (ml, mr) = pan_for_profile(-10_000, SpatialAudioProfile::MonoAccessible);
    assert_eq!((ml, mr), (5_000, 5_000));

    let b1 = WeatherLapidaryCueBundle::build(
        343,
        9_000,
        2_000,
        LapidaryCueTier::FlawlessReverseIntaglio,
        SpatialAudioProfile::HeadphoneBinauralHrtf,
        true,
    );
    let b2 = WeatherLapidaryCueBundle::build(
        343,
        9_000,
        2_000,
        LapidaryCueTier::FlawlessReverseIntaglio,
        SpatialAudioProfile::HeadphoneBinauralHrtf,
        true,
    );
    assert_eq!(b1, b2);
    assert_eq!(b1.lapidary_cue.pulse_count, 2);
    let reveal = build_lapidary_reveal_cue(
        LapidaryCueTier::EssexCrystalMasterwork,
        SpatialAudioProfile::StereoSpeakers,
        true,
    );
    assert!(reveal.haptic_amplitude_bps <= REDUCED_HAPTICS_CEILING_BPS);
}

#[test]
fn mute_suppression_cooldown_throttle_and_polyphony_stealing_hold() {
    let muted = AccessibilityConfig {
        muted: true,
        reduced_haptics: false,
        haptic_intensity_bps: BPS_SCALE,
        master_volume_bps: BPS_SCALE,
    };
    assert_eq!(
        compute_haptic_pulse(&TabletopAudioEvent::BoardWipeShockwave, &muted),
        None
    );

    let reduced = AccessibilityConfig {
        muted: false,
        reduced_haptics: true,
        haptic_intensity_bps: BPS_SCALE,
        master_volume_bps: BPS_SCALE,
    };
    let pulse = compute_haptic_pulse(
        &TabletopAudioEvent::CombatImpact {
            damage: u32::MAX,
            trample: true,
            lethal: true,
        },
        &reduced,
    )
    .expect("reduced haptic pulse emitted");
    assert!(pulse.low_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
    assert!(pulse.high_freq_bps <= REDUCED_HAPTICS_CEILING_BPS);
    assert!(pulse.duration_ms <= MAX_HAPTIC_DURATION_MS);

    let st0 = HapticThrottleState::new(100);
    let (st1, d1) = try_emit_haptic_pulse_pure(st0, 1_000, pulse, false, true);
    assert!(matches!(d1, HapticDispatchDecision::Emitted { .. }));
    let (st2, d2) = try_emit_haptic_pulse_pure(st1, 1_050, pulse, false, true);
    assert!(matches!(
        d2,
        HapticDispatchDecision::ThrottledCooldown { .. }
    ));
    let (_, d3) = try_emit_haptic_pulse_pure(st2, 900, pulse, false, true);
    assert!(matches!(
        d3,
        HapticDispatchDecision::ThrottledCooldown { .. }
    ));

    // Auto-pass tick throttle suppresses skipped phases but lets critical interrupts through.
    let mut throttle = AutoPassTickThrottle::new(250);
    assert_eq!(
        throttle.evaluate_tick(100, true, false),
        FastForwardCueDecision::SuppressSkippedPhase
    );
    assert_eq!(
        throttle.evaluate_tick(120, true, true),
        FastForwardCueDecision::Emit {
            gain_scale_bps: BPS_SCALE
        }
    );

    // Polyphony pool enforces cap and steals only strictly lower priority voices.
    let pool = BoundedSfxPolyphonyPool::new(2);
    let (pool, _) = allocate_sfx_voice_pure(pool, 0, 1, 10, 500);
    let (pool, _) = allocate_sfx_voice_pure(pool, 0, 2, 40, 500);
    let (pool, drop_eq) = allocate_sfx_voice_pure(pool, 10, 3, 10, 500);
    assert!(matches!(drop_eq, SfxAllocationDecision::DroppedCapFull));
    let (pool, steal_hi) = allocate_sfx_voice_pure(pool, 10, 4, 120, 500);
    assert!(matches!(
        steal_hi,
        SfxAllocationDecision::Stolen {
            evicted_voice_id: 1,
            evicted_priority: 10,
            ..
        }
    ));
    assert_eq!(pool.active_count, 2);
}
