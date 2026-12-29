#![forbid(unsafe_code)]

//! Integration QA covering acoustic thunder crack delay (`distance_m * 1000 / 343` ms),
//! active emitter pool saturation safety, attenuation gain basis-point clamping,
//! and 3D spatial pan distance consistency.

use ef_spatial_audio_director::{
    ActiveEmitterPoolState, AttenuationModel, DEFAULT_MAX_ACTIVE_EMITTERS, ListenerPose,
    MAX_ACTIVE_EMITTERS, MAX_ATTENUATION_GAIN_BPS, MAX_LIGHTNING_DISTANCE_M, MAX_THUNDER_DELAY_MS,
    MIN_ACTIVE_EMITTERS, MIN_ATTENUATION_GAIN_BPS, SPEED_OF_SOUND_INT_MPS, SpatialAudioBoundsError,
    Vec3, clamp_active_emitters, clamp_attenuation_gain_bps, clamp_max_active_emitters,
    compute_air_absorption_gain, compute_spatial_pan, scale_gain_by_attenuation_bps,
    thunder_delay_ms_checked, thunder_delay_ms_clamped, validate_attenuation_gain_bps,
};

#[test]
fn near_mid_far_lightning_strikes_match_exact_integer_thunder_delay_and_monotonicity() {
    assert_eq!(SPEED_OF_SOUND_INT_MPS, 343);

    // Near, mid, and far lightning distances in meters.
    let distances: [u64; 11] = [
        0,
        85,
        171,
        343,
        686,
        1_029,
        2_000,
        5_000,
        15_000,
        34_300,
        MAX_LIGHTNING_DISTANCE_M,
    ];

    let mut prev_delay = 0u64;
    for (idx, d) in distances.iter().copied().enumerate() {
        let expected = ((u128::from(d) * 1_000) / u128::from(SPEED_OF_SOUND_INT_MPS)) as u64;
        let checked = thunder_delay_ms_checked(d).expect("in-range strike must succeed");
        let clamped = thunder_delay_ms_clamped(d);
        assert_eq!(checked, expected, "distance {d}m mismatch");
        assert_eq!(clamped, expected, "clamped distance {d}m mismatch");
        assert!(clamped <= MAX_THUNDER_DELAY_MS);
        if idx > 0 {
            assert!(
                checked > prev_delay,
                "expected strictly increasing delay at {d}m ({checked} <= {prev_delay})"
            );
        }
        prev_delay = checked;
    }

    // Specific canonical checkpoints.
    assert_eq!(thunder_delay_ms_checked(85), Ok(247));
    assert_eq!(thunder_delay_ms_checked(343), Ok(1_000));
    assert_eq!(thunder_delay_ms_checked(686), Ok(2_000));
    assert_eq!(thunder_delay_ms_checked(1_029), Ok(3_000));
    assert_eq!(thunder_delay_ms_checked(34_300), Ok(100_000));

    // Fail-closed above MAX_LIGHTNING_DISTANCE_M and overflow-safe clamp on u64::MAX.
    assert_eq!(
        thunder_delay_ms_checked(MAX_LIGHTNING_DISTANCE_M + 1),
        Err(SpatialAudioBoundsError::LightningDistanceOutOfRange {
            distance_m: MAX_LIGHTNING_DISTANCE_M + 1,
            max_distance_m: MAX_LIGHTNING_DISTANCE_M,
        })
    );
    assert_eq!(thunder_delay_ms_clamped(u64::MAX), MAX_THUNDER_DELAY_MS);
}

#[test]
fn emitter_pool_saturates_and_drains_cleanly_without_overflow_or_underflow() {
    assert_eq!(clamp_max_active_emitters(0), MIN_ACTIVE_EMITTERS);
    assert_eq!(
        clamp_max_active_emitters(DEFAULT_MAX_ACTIVE_EMITTERS),
        DEFAULT_MAX_ACTIVE_EMITTERS
    );
    assert_eq!(clamp_max_active_emitters(u32::MAX), MAX_ACTIVE_EMITTERS);
    assert_eq!(clamp_active_emitters(u32::MAX, 0), MIN_ACTIVE_EMITTERS);

    // Fill to hard ceiling and reject overflow acquire.
    let mut pool = ActiveEmitterPoolState::new(u32::MAX);
    assert_eq!(pool.max_emitters, MAX_ACTIVE_EMITTERS);
    assert_eq!(
        pool.release_one(),
        Err(SpatialAudioBoundsError::NoActiveEmitterToRelease)
    );

    for expected_active in 1..=MAX_ACTIVE_EMITTERS {
        pool = pool
            .acquire_one()
            .expect("slot below ceiling must be acquired");
        assert_eq!(pool.active, expected_active);
    }

    assert_eq!(
        pool.acquire_one(),
        Err(SpatialAudioBoundsError::EmitterCapExceeded {
            active: MAX_ACTIVE_EMITTERS + 1,
            max_emitters: MAX_ACTIVE_EMITTERS,
        })
    );

    // Drain cleanly back to zero and reject underflow release.
    for remaining in (0..MAX_ACTIVE_EMITTERS).rev() {
        pool = pool.release_one().expect("active slot must release");
        assert_eq!(pool.active, remaining);
    }
    assert_eq!(
        pool.release_one(),
        Err(SpatialAudioBoundsError::NoActiveEmitterToRelease)
    );
}

#[test]
fn attenuation_gain_bps_clamping_and_3d_spatial_pan_attenuate_monotonically() {
    assert_eq!(clamp_attenuation_gain_bps(0), MIN_ATTENUATION_GAIN_BPS);
    assert_eq!(
        clamp_attenuation_gain_bps(u32::MAX),
        MAX_ATTENUATION_GAIN_BPS
    );
    assert_eq!(validate_attenuation_gain_bps(0), Ok(0));
    assert_eq!(
        validate_attenuation_gain_bps(MAX_ATTENUATION_GAIN_BPS),
        Ok(MAX_ATTENUATION_GAIN_BPS)
    );
    assert_eq!(
        validate_attenuation_gain_bps(MAX_ATTENUATION_GAIN_BPS + 1),
        Err(SpatialAudioBoundsError::GainOutOfRangeBps {
            gain_bps: MAX_ATTENUATION_GAIN_BPS + 1,
        })
    );

    // Multi-stage integer attenuation scaling is monotonically non-increasing and bounded.
    let mut gain = scale_gain_by_attenuation_bps(u32::MAX, 10_000);
    assert_eq!(gain, MAX_ATTENUATION_GAIN_BPS);
    for factor_bps in [8_500u32, 7_500, 5_000, 2_500, 0] {
        let next = scale_gain_by_attenuation_bps(gain, factor_bps);
        assert!(next <= gain);
        assert!(next <= MAX_ATTENUATION_GAIN_BPS);
        gain = next;
    }
    assert_eq!(gain, 0);

    // Cross-check 3D spatial pan distance attenuation and air absorption.
    let listener = ListenerPose::default();
    let attenuation = AttenuationModel {
        min_distance_m: 1.0,
        max_distance_m: 100.0,
        rolloff: 1.0,
        min_gain: 0.05,
        max_gain: 1.0,
    };
    let near_pan = compute_spatial_pan(&listener, Vec3::new(0.0, 0.0, 5.0), &attenuation, 48_000)
        .expect("near spatial pan");
    let mid_pan = compute_spatial_pan(&listener, Vec3::new(0.0, 0.0, 20.0), &attenuation, 48_000)
        .expect("mid spatial pan");
    let far_pan = compute_spatial_pan(&listener, Vec3::new(0.0, 0.0, 80.0), &attenuation, 48_000)
        .expect("far spatial pan");

    assert!(near_pan.attenuation_gain.is_finite());
    assert!(mid_pan.attenuation_gain.is_finite());
    assert!(far_pan.attenuation_gain.is_finite());
    assert!(near_pan.attenuation_gain >= mid_pan.attenuation_gain);
    assert!(mid_pan.attenuation_gain >= far_pan.attenuation_gain);

    let abs_near = compute_air_absorption_gain(5.0, 100.0);
    let abs_far = compute_air_absorption_gain(80.0, 100.0);
    assert!(abs_near.is_finite() && abs_far.is_finite());
    assert!(abs_near >= abs_far);
}
