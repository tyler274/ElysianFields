//! Integration tests for `ef_spatial_audio_director::emitter_and_thunder_delay_bounds`.

use ef_spatial_audio_director::{
    ActiveEmitterPoolState, DEFAULT_MAX_ACTIVE_EMITTERS, MAX_ACTIVE_EMITTERS,
    MAX_ATTENUATION_GAIN_BPS, MAX_LIGHTNING_DISTANCE_M, MAX_THUNDER_DELAY_MS, MIN_ACTIVE_EMITTERS,
    MIN_ATTENUATION_GAIN_BPS, SPATIAL_AUDIO_BOUNDS_KANI_HARNESS_COUNT, SpatialAudioBoundsError,
    clamp_active_emitters, clamp_attenuation_gain_bps, clamp_max_active_emitters,
    scale_gain_by_attenuation_bps, thunder_delay_ms_checked, thunder_delay_ms_clamped,
    validate_attenuation_gain_bps,
};

#[test]
fn emitter_cap_and_attenuation_gain_bps_bounds_hold() {
    assert_eq!(SPATIAL_AUDIO_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_max_active_emitters(0), MIN_ACTIVE_EMITTERS);
    assert_eq!(
        clamp_max_active_emitters(DEFAULT_MAX_ACTIVE_EMITTERS),
        DEFAULT_MAX_ACTIVE_EMITTERS
    );
    assert_eq!(clamp_max_active_emitters(u32::MAX), MAX_ACTIVE_EMITTERS);
    assert_eq!(clamp_active_emitters(999, 12), 12);

    let pool = ActiveEmitterPoolState::new(2);
    assert_eq!(
        pool.release_one(),
        Err(SpatialAudioBoundsError::NoActiveEmitterToRelease)
    );
    let p1 = pool.acquire_one().expect("emitter 1");
    let p2 = p1.acquire_one().expect("emitter 2");
    assert_eq!(
        p2.acquire_one(),
        Err(SpatialAudioBoundsError::EmitterCapExceeded {
            active: 3,
            max_emitters: 2,
        })
    );
    let p1_again = p2.release_one().expect("release emitter");
    assert_eq!(p1_again.active, 1);

    assert_eq!(clamp_attenuation_gain_bps(0), MIN_ATTENUATION_GAIN_BPS);
    assert_eq!(
        clamp_attenuation_gain_bps(u32::MAX),
        MAX_ATTENUATION_GAIN_BPS
    );
    assert_eq!(
        validate_attenuation_gain_bps(MAX_ATTENUATION_GAIN_BPS + 1),
        Err(SpatialAudioBoundsError::GainOutOfRangeBps {
            gain_bps: MAX_ATTENUATION_GAIN_BPS + 1,
        })
    );
    assert_eq!(scale_gain_by_attenuation_bps(8_000, 5_000), 4_000);
    assert_eq!(scale_gain_by_attenuation_bps(u32::MAX, u32::MAX), 10_000);
}

#[test]
fn thunder_delay_is_exact_monotonic_and_overflow_safe() {
    assert_eq!(thunder_delay_ms_clamped(0), 0);
    assert_eq!(thunder_delay_ms_clamped(343), 1_000);
    assert_eq!(thunder_delay_ms_clamped(1_000), 2_915);
    assert_eq!(
        thunder_delay_ms_clamped(MAX_LIGHTNING_DISTANCE_M),
        MAX_THUNDER_DELAY_MS
    );
    assert_eq!(thunder_delay_ms_clamped(u64::MAX), MAX_THUNDER_DELAY_MS);
    assert!(thunder_delay_ms_clamped(500) <= thunder_delay_ms_clamped(1_500));

    assert_eq!(thunder_delay_ms_checked(343), Ok(1_000));
    assert_eq!(
        thunder_delay_ms_checked(MAX_LIGHTNING_DISTANCE_M + 1),
        Err(SpatialAudioBoundsError::LightningDistanceOutOfRange {
            distance_m: MAX_LIGHTNING_DISTANCE_M + 1,
            max_distance_m: MAX_LIGHTNING_DISTANCE_M,
        })
    );
}
