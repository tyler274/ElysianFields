//! Clean-room E2E tests for kinetic menu spring stability (`NaN`/`Inf`/large `dt` guards),
//! damped convergence, and `MotionMode::ReducedMotion` 0 ms snapping.

#![forbid(unsafe_code)]

use bevy::math::Vec3;
use bevy_kinetic_ui::spring::{SpringParams, SpringScalar, SpringVec3};
use bevy_kinetic_ui::spring_and_stagger_bounds::{
    KineticBoundError, MAX_DAMPING_RATIO_BPS, MAX_SEQUENCE_MS, MAX_STAGGER_MS,
    checked_stagger_offset_ms_pure, validate_damping_ratio_bps_pure,
    validate_stagger_delay_ms_pure,
};
use bevy_kinetic_ui::theme::{KineticThemeStyle, MotionMode};

#[test]
fn g148_kinetic_springs_converge_under_damping_and_survive_extreme_dt() {
    let params = SpringParams::critically_damped(220.0);
    let mut scalar = SpringScalar::new(0.0, params);
    scalar.set_target(1.0, MotionMode::Standard);

    // Extreme dt values never explode or produce NaN/Inf.
    for bad_dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 100.0] {
        let out = scalar.step(bad_dt, MotionMode::Standard);
        assert!(out.is_finite(), "non-finite spring output for dt={bad_dt}");
        assert!(scalar.velocity.is_finite());
    }

    // Converges cleanly toward target=1.0 within bounded fixed steps.
    let mut fresh = SpringScalar::new(0.0, params);
    fresh.set_target(1.0, MotionMode::Standard);
    for _ in 0..180 {
        let v = fresh.step(1.0 / 60.0, MotionMode::Standard);
        assert!(v.is_finite());
    }
    assert!(
        (fresh.value - 1.0).abs() < 0.02,
        "spring failed to converge: {}",
        fresh.value
    );
    assert!(fresh.is_settled_default());

    // ReducedMotion snaps in 0 ms with zero residual velocity.
    fresh.set_target(42.0, MotionMode::ReducedMotion);
    assert_eq!(fresh.value, 42.0);
    assert_eq!(fresh.velocity, 0.0);
    assert!(fresh.is_settled_default());

    // 3D spring convergence + non-finite guard.
    let mut v3 = SpringVec3::new(Vec3::ZERO, params);
    v3.set_target(Vec3::new(3.0, -2.0, 5.0), MotionMode::Standard);
    for _ in 0..180 {
        let out = v3.step(1.0 / 60.0, MotionMode::Standard);
        assert!(out.is_finite());
    }
    assert!((v3.value - Vec3::new(3.0, -2.0, 5.0)).length() < 0.05);
}

#[test]
fn g148_all_kinetic_themes_and_stagger_bounds_hold() {
    for style in KineticThemeStyle::ALL {
        let preset = style.preset();
        assert!(preset.validate().is_ok());
        assert!(preset.panel_skew_factor().is_finite());
        assert!(preset.tab_skew_factor().is_finite());
    }

    assert!(validate_damping_ratio_bps_pure(MAX_DAMPING_RATIO_BPS).is_ok());
    assert!(validate_damping_ratio_bps_pure(MAX_DAMPING_RATIO_BPS + 1).is_err());
    assert!(validate_stagger_delay_ms_pure(MAX_STAGGER_MS).is_ok());
    assert!(validate_stagger_delay_ms_pure(MAX_STAGGER_MS + 1).is_err());
    assert_eq!(checked_stagger_offset_ms_pure(8, 50), Ok(400));
    assert!(matches!(
        checked_stagger_offset_ms_pure(MAX_SEQUENCE_MS + 1, 1),
        Err(KineticBoundError::SequenceDurationExceeded { .. })
    ));
}
