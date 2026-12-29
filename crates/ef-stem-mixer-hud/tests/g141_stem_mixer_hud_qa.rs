#![forbid(unsafe_code)]
//! Wave G141.54 QA suite for `ef-stem-mixer-hud`.
//!
//! Covers:
//! - Stem volume clamping (`0..=10_000` bps) and channel-index validation
//! - Mute/solo matrix precedence and inactive-slot zeroing
//! - Commercial narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`) & fail-closed gate
//! - Deterministic `showcase_stem_mixer_hud` snapshots and FNV-1a digests

use ef_stem_mixer_hud::{
    CANONICAL_NARRATOR_FALLBACK_ID, DEFAULT_STEM_CHANNEL_COUNT, DistributionProfile,
    MAX_STEM_CHANNELS, STEM_VOLUME_BPS_SCALE, StemChannel, StemLicenseDisposition,
    StemMixerBoundsError, StemMixerHud, VoiceStemBinding, apply_stem_mute_solo_matrix_pure,
    clamp_stem_volume_bps_pure, effective_stem_gain_bps_pure, evaluate_licensing, fnv1a_64,
    fnv1a_hex, showcase_stem_mixer_hud, validate_stem_channel_index_pure,
};

#[test]
fn stem_volume_clamping_channel_bounds_and_mute_solo_matrix_hold() {
    assert_eq!(clamp_stem_volume_bps_pure(u16::MAX), STEM_VOLUME_BPS_SCALE);
    assert_eq!(clamp_stem_volume_bps_pure(4_200), 4_200);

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

    // Out-of-range channel always yields 0.
    assert_eq!(
        effective_stem_gain_bps_pure(STEM_VOLUME_BPS_SCALE, MAX_STEM_CHANNELS, 0, 0),
        0
    );
    // Mute beats solo.
    assert_eq!(effective_stem_gain_bps_pure(8_000, 1, 0b0010, 0b0010), 0);
    // Non-solo channel silenced when another channel is soloed.
    assert_eq!(effective_stem_gain_bps_pure(8_000, 0, 0, 0b0010), 0);
    assert_eq!(effective_stem_gain_bps_pure(8_000, 1, 0, 0b0010), 8_000);

    // Inactive channels (>= channel_count) stay strictly 0 and cannot hijack solo.
    let vols = [u16::MAX; MAX_STEM_CHANNELS];
    let out = apply_stem_mute_solo_matrix_pure(
        &vols,
        DEFAULT_STEM_CHANNEL_COUNT,
        0b0000_0001,                  // mute ch 0
        1 << (MAX_STEM_CHANNELS - 1), // inactive high solo bit must be masked off
    );
    assert_eq!(out[0], 0);
    for &gain in &out[1..DEFAULT_STEM_CHANNEL_COUNT] {
        assert_eq!(gain, STEM_VOLUME_BPS_SCALE);
    }
    for &gain in &out[DEFAULT_STEM_CHANNEL_COUNT..MAX_STEM_CHANNELS] {
        assert_eq!(gain, 0);
    }
}

#[test]
fn licensing_gate_fallback_uuid_and_showcase_determinism_hold() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_ID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let cloned = VoiceStemBinding::ogg_cloned(
        "vo.clone",
        StemChannel::Voice,
        "Cloned Voice",
        "99999999-8888-7777-6666-555555555555",
        "clip.ogg",
        "measured calm alto",
    );
    let native = VoiceStemBinding::native(
        "vo.native",
        StemChannel::Narrator,
        "Narrator",
        CANONICAL_NARRATOR_FALLBACK_ID,
    );

    let comm = evaluate_licensing(
        DistributionProfile::Commercial,
        &[cloned.clone(), native.clone()],
    );
    assert!(comm.compliant);
    assert_eq!(comm.fallback_substituted_count, 1);
    assert_eq!(
        comm.entries[0].resolved_voice_id,
        CANONICAL_NARRATOR_FALLBACK_ID
    );
    assert!(matches!(
        comm.entries[0].disposition,
        StemLicenseDisposition::FallbackSubstituted { .. }
    ));

    let non_comm = evaluate_licensing(DistributionProfile::NonCommercial, &[cloned, native]);
    assert_eq!(non_comm.fallback_substituted_count, 0);

    let snap_a = showcase_stem_mixer_hud();
    let snap_b = showcase_stem_mixer_hud();
    assert_eq!(snap_a, snap_b);
    assert_eq!(
        fnv1a_hex(fnv1a_64(b"ef-stem-mixer")),
        fnv1a_hex(fnv1a_64(b"ef-stem-mixer"))
    );

    let mut hud = StemMixerHud::new();
    hud.set_muted(StemChannel::Music, true);
    let d1 = hud.digest_hex();
    hud.set_soloed(StemChannel::Voice, true);
    assert_ne!(hud.digest_hex(), d1);
}
