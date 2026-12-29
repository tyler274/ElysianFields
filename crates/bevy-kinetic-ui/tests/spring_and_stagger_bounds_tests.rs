use bevy_kinetic_ui::{
    CRITICALLY_DAMPED_BPS, KineticBoundError, MAX_DAMPING_RATIO_BPS, MAX_SEQUENCE_MS,
    MAX_STAGGER_MS, SpringDampingRegime, checked_stagger_offset_ms_pure,
    clamp_damping_ratio_bps_pure, clamp_stagger_delay_ms_pure, clamped_stagger_offset_ms_pure,
    classify_damping_regime_pure, validate_damping_ratio_bps_pure, validate_stagger_delay_ms_pure,
};

#[test]
fn damping_ratio_bounds_and_regime_classification() {
    assert_eq!(clamp_damping_ratio_bps_pure(50_000), MAX_DAMPING_RATIO_BPS);
    assert_eq!(validate_damping_ratio_bps_pure(10_000), Ok(10_000));
    assert_eq!(
        validate_damping_ratio_bps_pure(MAX_DAMPING_RATIO_BPS + 1),
        Err(KineticBoundError::DampingRatioOutOfRange {
            damping_bps: MAX_DAMPING_RATIO_BPS + 1,
        })
    );
    assert_eq!(
        classify_damping_regime_pure(0),
        SpringDampingRegime::Undamped
    );
    assert_eq!(
        classify_damping_regime_pure(7_500),
        SpringDampingRegime::Underdamped
    );
    assert_eq!(
        classify_damping_regime_pure(CRITICALLY_DAMPED_BPS),
        SpringDampingRegime::CriticallyDamped
    );
    assert_eq!(
        classify_damping_regime_pure(15_000),
        SpringDampingRegime::Overdamped
    );
}

#[test]
fn stagger_delay_and_sequence_duration_bounds_are_overflow_safe() {
    assert_eq!(clamp_stagger_delay_ms_pure(9_999), MAX_STAGGER_MS);
    assert_eq!(validate_stagger_delay_ms_pure(45), Ok(45));
    assert_eq!(
        validate_stagger_delay_ms_pure(MAX_STAGGER_MS + 1),
        Err(KineticBoundError::StaggerDelayOutOfRange {
            delay_ms: MAX_STAGGER_MS + 1,
        })
    );

    assert_eq!(checked_stagger_offset_ms_pure(20, 500), Ok(10_000));
    assert_eq!(
        checked_stagger_offset_ms_pure(21, 500),
        Err(KineticBoundError::SequenceDurationExceeded {
            index: 21,
            delay_ms: 500,
        })
    );
    assert_eq!(
        checked_stagger_offset_ms_pure(u32::MAX, 500),
        Err(KineticBoundError::SequenceDurationExceeded {
            index: u32::MAX,
            delay_ms: 500,
        })
    );
    assert_eq!(
        clamped_stagger_offset_ms_pure(u32::MAX, 500),
        MAX_SEQUENCE_MS
    );
}
