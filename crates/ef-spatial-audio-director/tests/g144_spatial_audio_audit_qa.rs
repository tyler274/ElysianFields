#![forbid(unsafe_code)]
//! G144.17 QA suite for `ef-spatial-audio-director`: non-finite VBAP/stereo/ITD
//! guards, Doppler-free guarantees, emitter pool bounds, and checked 343 m/s thunder delays.

use ef_spatial_audio_director::{
    ActiveEmitterPoolState, AttenuationModel, ListenerPose, MAX_ACTIVE_EMITTERS,
    MAX_ATTENUATION_GAIN_BPS, MAX_LIGHTNING_DISTANCE_M, MAX_THUNDER_DELAY_MS,
    SpatialAudioBoundsError, Vec3, clamp_attenuation_gain_bps, compute_air_absorption_gain,
    compute_itd_seconds, compute_spatial_pan_doppler_free, compute_stereo_gains,
    compute_vbap_51_gains, scale_gain_by_attenuation_bps, thunder_delay_ms_checked,
    thunder_delay_ms_clamped, validate_attenuation_gain_bps,
};

#[test]
fn stereo_vbap_itd_and_attenuation_sanitize_non_finite_and_stay_doppler_free() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let stereo = compute_stereo_gains(bad);
        assert!(
            stereo
                .iter()
                .all(|g| g.is_finite() && (0.0..=1.0).contains(g))
        );
        let vbap = compute_vbap_51_gains(bad);
        assert!(
            vbap.iter()
                .all(|g| g.is_finite() && (0.0..=1.0).contains(g))
        );
        assert_eq!(vbap[3], 0.0, "LFE must remain 0.0 for point sources");
        assert_eq!(compute_itd_seconds(bad), 0.0);
        let air = compute_air_absorption_gain(bad, bad);
        assert!(air.is_finite() && (0.55..=1.0).contains(&air));
    }

    let listener = ListenerPose::default();
    let atten = AttenuationModel::default();
    let pan = compute_spatial_pan_doppler_free(
        &listener,
        Vec3::new(3.0, 0.0, -4.0),
        Vec3::new(500.0, -200.0, 300.0),
        &atten,
        48_000,
    )
    .expect("valid spatial pan");
    assert_eq!(pan.doppler_shift_ratio, 1.0);
    assert!(pan.surround_gains[3] == 0.0);
    assert!(pan.itd_seconds > 0.0);

    // Invalid NaN source position fails closed.
    assert!(
        compute_spatial_pan_doppler_free(
            &listener,
            Vec3::new(f32::NAN, 0.0, -1.0),
            Vec3::ZERO,
            &atten,
            48_000
        )
        .is_err()
    );
}

#[test]
fn emitter_pool_gain_bps_and_checked_thunder_delays_fail_closed() {
    let empty = ActiveEmitterPoolState::new(0);
    assert_eq!(empty.max_emitters, 1);
    assert_eq!(
        empty.release_one(),
        Err(SpatialAudioBoundsError::NoActiveEmitterToRelease)
    );
    let one = empty.acquire_one().expect("acquire 1");
    assert!(matches!(
        one.acquire_one(),
        Err(SpatialAudioBoundsError::EmitterCapExceeded { .. })
    ));
    assert_eq!(
        ActiveEmitterPoolState::new(u32::MAX).max_emitters,
        MAX_ACTIVE_EMITTERS
    );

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
    assert!(scale_gain_by_attenuation_bps(u32::MAX, u32::MAX) <= MAX_ATTENUATION_GAIN_BPS);

    assert_eq!(thunder_delay_ms_checked(343), Ok(1_000));
    assert_eq!(
        thunder_delay_ms_checked(MAX_LIGHTNING_DISTANCE_M + 1),
        Err(SpatialAudioBoundsError::LightningDistanceOutOfRange {
            distance_m: MAX_LIGHTNING_DISTANCE_M + 1,
            max_distance_m: MAX_LIGHTNING_DISTANCE_M,
        })
    );
    assert_eq!(thunder_delay_ms_clamped(u64::MAX), MAX_THUNDER_DELAY_MS);
}
