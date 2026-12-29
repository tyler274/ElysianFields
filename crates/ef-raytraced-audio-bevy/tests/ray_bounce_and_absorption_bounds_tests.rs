use ef_raytraced_audio_bevy::{
    ABSORPTION_BPS_SCALE, AcousticBoundError, DEFAULT_MAX_REFLECTION_TAPS, MAX_BOUNCE_DEPTH,
    attenuate_multi_bounce_energy_pure, clamp_absorption_bps_pure, clamp_bounce_depth_pure,
    reflect_energy_bps_pure, validate_absorption_bps_pure, validate_bounce_depth_pure,
};

#[test]
fn bounce_depth_and_absorption_bps_clamp_and_validate() {
    const { assert!(DEFAULT_MAX_REFLECTION_TAPS == bevy_binaural_dsp::MAX_EARLY_TAPS) };

    assert_eq!(clamp_bounce_depth_pure(0), 0);
    assert_eq!(clamp_bounce_depth_pure(255), MAX_BOUNCE_DEPTH);
    assert_eq!(validate_bounce_depth_pure(4), Ok(4));
    assert_eq!(
        validate_bounce_depth_pure(MAX_BOUNCE_DEPTH + 1),
        Err(AcousticBoundError::BounceDepthExceeded {
            depth: MAX_BOUNCE_DEPTH + 1,
            max_depth: MAX_BOUNCE_DEPTH,
        })
    );

    assert_eq!(clamp_absorption_bps_pure(20_000), ABSORPTION_BPS_SCALE);
    assert_eq!(validate_absorption_bps_pure(2_500), Ok(2_500));
    assert_eq!(
        validate_absorption_bps_pure(ABSORPTION_BPS_SCALE + 1),
        Err(AcousticBoundError::AbsorptionOutOfRange {
            absorption_bps: ABSORPTION_BPS_SCALE + 1,
        })
    );
}

#[test]
fn reflection_energy_attenuates_monotonically() {
    assert_eq!(reflect_energy_bps_pure(10_000, 0), 10_000);
    assert_eq!(reflect_energy_bps_pure(10_000, 2_500), 7_500);
    assert_eq!(reflect_energy_bps_pure(10_000, ABSORPTION_BPS_SCALE), 0);
    assert_eq!(reflect_energy_bps_pure(u32::MAX, 0), u32::MAX);
    assert_eq!(reflect_energy_bps_pure(u32::MAX, ABSORPTION_BPS_SCALE), 0);

    let mut prev = 10_000_u32;
    for b in 0..=8_u8 {
        let cur = attenuate_multi_bounce_energy_pure(10_000, 2_500, b);
        assert!(cur <= prev);
        prev = cur;
    }
    assert!(prev < 1_500);
}
