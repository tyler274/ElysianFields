#![forbid(unsafe_code)]
//! G145.4 E2E QA suite for `bevy-raytraced-audio`.
//!
//! Covers pure-integer headphone ITD/ILD bounds, bounce caps, and strict
//! acoustic energy conservation under extreme inputs.

use bevy_raytraced_audio::{
    AUDIO_BPS_SCALE, MAX_HEADPHONE_ITD_US, MAX_ROOM_REFLECTION_BOUNCES, SpatialAudioBoundsError,
    SpatialBinauralParams, compute_acoustic_energy_split_pure, compute_clamped_itd_us_pure,
    validate_spatial_binaural_room_params,
};

#[test]
fn headphone_itd_and_energy_conservation_stay_bounded() {
    assert_eq!(compute_clamped_itd_us_pure(0), 0);
    assert_eq!(compute_clamped_itd_us_pure(90_000), MAX_HEADPHONE_ITD_US);
    assert_eq!(compute_clamped_itd_us_pure(u32::MAX), MAX_HEADPHONE_ITD_US);

    let split = compute_acoustic_energy_split_pure(u64::MAX, 4_000, 3_500).expect("valid split");
    assert_eq!(
        u128::from(split.reflected_units)
            + u128::from(split.absorbed_units)
            + u128::from(split.transmitted_units),
        u128::from(u64::MAX)
    );
    assert!(compute_acoustic_energy_split_pure(1_000, 6_000, 4_001).is_none());

    let bad_bounce = SpatialBinauralParams {
        itd_us: 350,
        ild_bps: 5_000,
        bounce_count: MAX_ROOM_REFLECTION_BOUNCES + 1,
        absorption_bps: 2_000,
        reflection_bps: 3_000,
        incident_energy_units: 1_000,
    };
    assert_eq!(
        validate_spatial_binaural_room_params(&bad_bounce),
        Err(SpatialAudioBoundsError::BounceCapExceeded {
            bounces: MAX_ROOM_REFLECTION_BOUNCES + 1
        })
    );

    let ok = SpatialBinauralParams {
        bounce_count: MAX_ROOM_REFLECTION_BOUNCES,
        absorption_bps: AUDIO_BPS_SCALE,
        reflection_bps: 0,
        ..bad_bounce
    };
    let ok_split = validate_spatial_binaural_room_params(&ok).expect("valid params");
    assert_eq!(ok_split.absorbed_units, 1_000);
    assert_eq!(ok_split.reflected_units, 0);
    assert_eq!(ok_split.transmitted_units, 0);
}
