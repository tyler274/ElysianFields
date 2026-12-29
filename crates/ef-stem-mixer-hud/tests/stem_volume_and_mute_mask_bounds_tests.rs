//! Integration tests for stem volume basis-point clamping, bounded channel-index
//! validation, and deterministic solo/mute effective-gain rules.

use ef_stem_mixer_hud::{
    DEFAULT_STEM_CHANNEL_COUNT, MAX_STEM_CHANNELS, STEM_VOLUME_BPS_SCALE, StemMixerBoundsError,
    apply_stem_mute_solo_matrix_pure, clamp_stem_volume_bps_pure, effective_stem_gain_bps_pure,
    validate_stem_channel_index_pure,
};

#[test]
fn validates_volume_clamping_and_channel_index_bounds() {
    assert_eq!(clamp_stem_volume_bps_pure(0), 0);
    assert_eq!(clamp_stem_volume_bps_pure(7_500), 7_500);
    assert_eq!(clamp_stem_volume_bps_pure(20_000), STEM_VOLUME_BPS_SCALE);

    assert_eq!(
        validate_stem_channel_index_pure(0, 0),
        Err(StemMixerBoundsError::ZeroChannelCount)
    );
    assert_eq!(
        validate_stem_channel_index_pure(0, MAX_STEM_CHANNELS + 1),
        Err(StemMixerBoundsError::ChannelCountTooLarge {
            count: MAX_STEM_CHANNELS + 1,
            max: MAX_STEM_CHANNELS,
        })
    );
    assert_eq!(
        validate_stem_channel_index_pure(DEFAULT_STEM_CHANNEL_COUNT, DEFAULT_STEM_CHANNEL_COUNT),
        Err(StemMixerBoundsError::ChannelIndexOutOfBounds {
            index: DEFAULT_STEM_CHANNEL_COUNT,
            count: DEFAULT_STEM_CHANNEL_COUNT,
        })
    );
    assert_eq!(
        validate_stem_channel_index_pure(6, DEFAULT_STEM_CHANNEL_COUNT),
        Ok(6)
    );
}

#[test]
fn solo_and_mute_effective_gain_matrix_follows_precedence() {
    // Mute overrides both base volume and solo.
    assert_eq!(effective_stem_gain_bps_pure(9_000, 1, 1 << 1, 1 << 1), 0);
    // Non-solo channel is silenced when another channel is soloed.
    assert_eq!(effective_stem_gain_bps_pure(9_000, 2, 0, 1 << 1), 0);
    // Soloed unmuted channel retains clamped gain.
    assert_eq!(
        effective_stem_gain_bps_pure(12_000, 1, 0, 1 << 1),
        STEM_VOLUME_BPS_SCALE
    );
    // Out-of-range channel index fails closed to zero gain.
    assert_eq!(
        effective_stem_gain_bps_pure(8_000, MAX_STEM_CHANNELS, 0, 0),
        0
    );

    let mut volumes = [8_000_u16; MAX_STEM_CHANNELS];
    volumes[0] = 12_000;
    volumes[2] = 5_000;
    // Solo on channel 2 plus stray solo bit on inactive channel 15 (ignored).
    let out = apply_stem_mute_solo_matrix_pure(
        &volumes,
        DEFAULT_STEM_CHANNEL_COUNT,
        1 << 0,
        (1 << 2) | (1 << 15),
    );
    assert_eq!(out[0], 0);
    assert_eq!(out[1], 0);
    assert_eq!(out[2], 5_000);
    assert!(out[DEFAULT_STEM_CHANNEL_COUNT..].iter().all(|&g| g == 0));
}
