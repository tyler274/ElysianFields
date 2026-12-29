//! G144.49 QA audit suite for `bevy-kinetic-ui`:
//! - Non-finite spring snaps, targets, and settle thresholds never poison state
//! - `MotionMode::ReducedMotion` snaps instantaneously (`0 ms`)
//! - Stagger delay and sequence duration bounds remain overflow-safe

#![forbid(unsafe_code)]

use bevy::math::Vec3;
use bevy_kinetic_ui::spring::{SpringParams, SpringScalar, SpringVec3};
use bevy_kinetic_ui::spring_and_stagger_bounds::{
    KineticBoundError, MAX_DAMPING_RATIO_BPS, MAX_SEQUENCE_MS, MAX_STAGGER_MS,
    checked_stagger_offset_ms_pure, validate_damping_ratio_bps_pure,
    validate_stagger_delay_ms_pure,
};
use bevy_kinetic_ui::theme::MotionMode;

#[test]
fn springs_sanitize_non_finite_values_and_snap_in_reduced_motion() {
    let params = SpringParams::critically_damped(180.0);
    let mut scalar = SpringScalar::new(1.0, params);
    scalar.snap_to(f32::NAN);
    assert_eq!(scalar.value, 0.0);
    assert_eq!(scalar.target, 0.0);

    scalar.set_target(f32::INFINITY, MotionMode::Standard);
    assert_eq!(scalar.target, 0.0);
    scalar.value = f32::NAN;
    assert!(!scalar.is_settled(f32::INFINITY));
    let stepped = scalar.step(0.016, MotionMode::Standard);
    assert!(stepped.is_finite());

    scalar.set_target(10.0, MotionMode::ReducedMotion);
    assert_eq!(scalar.value, 10.0);
    assert_eq!(scalar.velocity, 0.0);
    assert!(scalar.is_settled_default());

    let mut v = SpringVec3::new(Vec3::ZERO, params);
    v.snap_to(Vec3::new(f32::NAN, f32::INFINITY, 2.0));
    assert_eq!(v.value, Vec3::new(0.0, 0.0, 2.0));
    v.set_target(Vec3::new(3.0, 4.0, 5.0), MotionMode::ReducedMotion);
    assert_eq!(v.value, Vec3::new(3.0, 4.0, 5.0));
    assert_eq!(v.velocity, Vec3::ZERO);
    v.value.x = f32::NAN;
    assert!(!v.is_settled(f32::INFINITY));
    let v_step = v.step(0.016, MotionMode::Standard);
    assert!(v_step.is_finite());
}

#[test]
fn spring_damping_and_stagger_bounds_fail_closed() {
    assert!(validate_damping_ratio_bps_pure(MAX_DAMPING_RATIO_BPS).is_ok());
    assert!(matches!(
        validate_damping_ratio_bps_pure(MAX_DAMPING_RATIO_BPS + 1),
        Err(KineticBoundError::DampingRatioOutOfRange { .. })
    ));
    assert!(validate_stagger_delay_ms_pure(MAX_STAGGER_MS).is_ok());
    assert!(matches!(
        validate_stagger_delay_ms_pure(MAX_STAGGER_MS + 1),
        Err(KineticBoundError::StaggerDelayOutOfRange { .. })
    ));
    assert_eq!(checked_stagger_offset_ms_pure(10, 100), Ok(1_000));
    assert!(matches!(
        checked_stagger_offset_ms_pure(u32::MAX, 10),
        Err(KineticBoundError::SequenceDurationExceeded { .. })
    ));
    assert!(checked_stagger_offset_ms_pure(MAX_SEQUENCE_MS + 1, 1).is_err());
}
