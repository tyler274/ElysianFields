//! Integration tests for pure-integer audio playback bus gain clamping, sidechain
//! ducking monotonicity, mute override precedence, and bounded channel pool caps.

use ef_audio_playback_bridge::{
    AudioBusKind, DEFAULT_DUCK_FLOOR_BPS, MAX_PLAYBACK_CHANNELS, PLAYBACK_GAIN_BPS_SCALE,
    PlaybackBusPoolState, PlaybackChannelBoundsError, acquire_channels_bounded_pure,
    apply_ducking_and_mute_pure, clamp_bus_gain_bps_pure, compute_bus_effective_gain_bps,
    release_channels_bounded_pure,
};

#[test]
fn gain_clamp_ducking_monotonicity_and_mute_override_hold() {
    assert_eq!(clamp_bus_gain_bps_pure(15_000), PLAYBACK_GAIN_BPS_SCALE);
    assert_eq!(clamp_bus_gain_bps_pure(7_500), 7_500);

    // Mute strictly overrides gain, attenuation, and floor.
    assert_eq!(apply_ducking_and_mute_pure(10_000, 0, 5_000, true), 0);
    assert_eq!(
        compute_bus_effective_gain_bps(AudioBusKind::Music, 8_000, true, false, 0),
        0
    );

    // Attenuation monotonically lowers gain and respects floor.
    let mild = apply_ducking_and_mute_pure(8_000, 2_500, DEFAULT_DUCK_FLOOR_BPS, false);
    let heavy = apply_ducking_and_mute_pure(8_000, 9_500, DEFAULT_DUCK_FLOOR_BPS, false);
    assert_eq!(mild, 6_000);
    assert_eq!(heavy, DEFAULT_DUCK_FLOOR_BPS);
    assert!(heavy <= mild && mild <= 8_000);

    // Effective floor never amplifies a quiet bus above its base gain.
    assert_eq!(apply_ducking_and_mute_pure(800, 5_000, 2_000, false), 800);

    // Sidechain ducking applies only to Music and Ambience buses.
    assert_eq!(
        compute_bus_effective_gain_bps(AudioBusKind::Dialogue, 8_000, false, true, 5_000),
        8_000
    );
    assert_eq!(
        compute_bus_effective_gain_bps(AudioBusKind::Music, 8_000, false, true, 5_000),
        4_000
    );
    assert_eq!(
        compute_bus_effective_gain_bps(AudioBusKind::Ambience, 8_000, false, true, 5_000),
        4_000
    );
}

#[test]
fn playback_channel_pool_enforces_cap_and_conservation() {
    assert_eq!(
        PlaybackBusPoolState::new(0),
        Err(PlaybackChannelBoundsError::ZeroChannelCap)
    );
    assert_eq!(
        PlaybackBusPoolState::new(MAX_PLAYBACK_CHANNELS + 1),
        Err(PlaybackChannelBoundsError::ChannelCapTooLarge {
            cap: MAX_PLAYBACK_CHANNELS + 1,
            max: MAX_PLAYBACK_CHANNELS,
        })
    );

    let mut pool = PlaybackBusPoolState::new(16).expect("valid pool");
    assert_eq!(pool.acquire(10), (10, 0));
    assert_eq!(pool.acquire(12), (6, 6));
    assert_eq!(pool.active_channels, 16);
    assert_eq!(pool.total_rejected, 6);
    assert!(pool.invariants_hold());

    assert_eq!(pool.release(20), 16);
    assert_eq!(pool.active_channels, 0);
    assert_eq!(pool.total_released, 16);
    assert!(pool.invariants_hold());

    assert_eq!(acquire_channels_bounded_pure(60, 10, 64), (64, 4, 6));
    assert_eq!(release_channels_bounded_pure(3, 8), (0, 3));
}
