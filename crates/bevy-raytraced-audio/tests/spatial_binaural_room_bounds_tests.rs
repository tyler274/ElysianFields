//! Integration tests for pure-integer spatial binaural ITD/ILD, bounce cap,
//! room absorption, and strict acoustic energy conservation bounds.

use bevy_raytraced_audio::spatial_binaural_room_bounds::{
    AUDIO_BPS_SCALE, MAX_HEADPHONE_ITD_US, MAX_ROOM_REFLECTION_BOUNCES, SpatialAudioBoundsError,
    SpatialBinauralParams, compute_clamped_itd_us_pure, validate_spatial_binaural_room_params,
};

fn valid_params() -> SpatialBinauralParams {
    SpatialBinauralParams {
        itd_us: 450,
        ild_bps: 6_200,
        bounce_count: 8,
        absorption_bps: 3_500,
        reflection_bps: 5_000,
        incident_energy_units: 100_003,
    }
}

#[test]
fn accepts_valid_params_and_strictly_conserves_acoustic_energy() {
    let split = validate_spatial_binaural_room_params(&valid_params()).expect("valid params");
    assert!(split.reflected_units + split.absorbed_units <= split.incident_units);
    assert_eq!(
        split.reflected_units + split.absorbed_units + split.transmitted_units,
        split.incident_units
    );
    assert_eq!(compute_clamped_itd_us_pure(0), 0);
    assert_eq!(compute_clamped_itd_us_pure(90_000), MAX_HEADPHONE_ITD_US);
    assert_eq!(compute_clamped_itd_us_pure(180_000), MAX_HEADPHONE_ITD_US);
}

#[test]
fn rejects_itd_ild_bounce_absorption_and_energy_violations() {
    assert_eq!(
        validate_spatial_binaural_room_params(&SpatialBinauralParams {
            itd_us: MAX_HEADPHONE_ITD_US + 1,
            ..valid_params()
        }),
        Err(SpatialAudioBoundsError::ItdOutOfBounds {
            itd_us: MAX_HEADPHONE_ITD_US + 1
        })
    );
    assert_eq!(
        validate_spatial_binaural_room_params(&SpatialBinauralParams {
            ild_bps: AUDIO_BPS_SCALE + 1,
            ..valid_params()
        }),
        Err(SpatialAudioBoundsError::IldOutOfBounds {
            ild_bps: AUDIO_BPS_SCALE + 1
        })
    );
    assert_eq!(
        validate_spatial_binaural_room_params(&SpatialBinauralParams {
            bounce_count: MAX_ROOM_REFLECTION_BOUNCES + 1,
            ..valid_params()
        }),
        Err(SpatialAudioBoundsError::BounceCapExceeded {
            bounces: MAX_ROOM_REFLECTION_BOUNCES + 1
        })
    );
    assert_eq!(
        validate_spatial_binaural_room_params(&SpatialBinauralParams {
            absorption_bps: AUDIO_BPS_SCALE + 1,
            ..valid_params()
        }),
        Err(SpatialAudioBoundsError::AbsorptionOutOfBounds {
            absorption_bps: AUDIO_BPS_SCALE + 1
        })
    );
    assert_eq!(
        validate_spatial_binaural_room_params(&SpatialBinauralParams {
            reflection_bps: 6_500,
            absorption_bps: 4_000,
            ..valid_params()
        }),
        Err(SpatialAudioBoundsError::EnergyConservationViolated {
            reflected_bps: 6_500,
            absorbed_bps: 4_000
        })
    );
}
