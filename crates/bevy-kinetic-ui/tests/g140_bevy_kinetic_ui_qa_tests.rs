//! Integration QA for `bevy-kinetic-ui`: spring easing convergence and stability,
//! stagger/sequence integer bounds, `ReducedMotion` instant-snap accessibility,
//! and skewed-UV / camera-choreography / SFX clamping invariants.

use bevy::math::Vec3;
use bevy_kinetic_ui::{
    CRITICALLY_DAMPED_BPS, CameraChoreographer, KineticBoundError, KineticThemePreset,
    MAX_DAMPING_RATIO_BPS, MAX_SEQUENCE_MS, MAX_STAGGER_MS, MenuTabId, MotionMode,
    REDUCED_MOTION_SPEED_SCALE, SpringDampingRegime, SpringParams, SpringScalar, SpringVec3,
    UiSfxEvent, UiSfxKind, checked_stagger_offset_ms_pure, clamp_damping_ratio_bps_pure,
    clamp_stagger_delay_ms_pure, clamped_stagger_offset_ms_pure, classify_damping_regime_pure,
    cubic_bezier_eval, damping_ratio_from_overshoot, evaluate_halftone_drift, evaluate_skewed_uv,
    evaluate_wipe_progress, exp_ease_out, overshoot_ratio, settle_time_ms,
    shortest_angle_delta_deg, validate_damping_ratio_bps_pure, validate_stagger_delay_ms_pure,
};

#[test]
fn spring_easing_converges_without_nan_and_obeys_damping_bounds() {
    // Integer damping regime classification and range enforcement.
    assert_eq!(
        clamp_damping_ratio_bps_pure(u16::MAX),
        MAX_DAMPING_RATIO_BPS
    );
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
        classify_damping_regime_pure(6_500),
        SpringDampingRegime::Underdamped
    );
    assert_eq!(
        classify_damping_regime_pure(CRITICALLY_DAMPED_BPS),
        SpringDampingRegime::CriticallyDamped
    );
    assert_eq!(
        classify_damping_regime_pure(14_000),
        SpringDampingRegime::Overdamped
    );

    // Analytical damping/overshoot round-trip and finite settle time.
    let target_overshoot = 0.065_f32;
    let zeta = damping_ratio_from_overshoot(target_overshoot);
    let actual_overshoot = overshoot_ratio(zeta);
    assert!((actual_overshoot - target_overshoot).abs() < 1e-3);

    let params = SpringParams::from_overshoot_and_settle_ms(target_overshoot, 280.0);
    let settle = settle_time_ms(params.omega_n, params.damping_ratio);
    assert!(settle.is_finite() && settle > 0.0 && settle < 1_000.0);

    // Scalar spring converges cleanly to target across 60 Hz ticks.
    let mut scalar = SpringScalar::new(0.0, params);
    scalar.set_target(100.0, MotionMode::Standard);
    let mut max_seen = 0.0_f32;
    for _ in 0..120 {
        let v = scalar.step(1.0 / 60.0, MotionMode::Standard);
        assert!(v.is_finite());
        max_seen = max_seen.max(v);
    }
    assert!((scalar.value - 100.0).abs() < 0.05);
    assert!(max_seen > 100.0 && max_seen < 112.0);

    // Vec3 spring converges cleanly to target without drift or NaN.
    let goal = Vec3::new(4.0, -3.0, 2.0);
    let mut vec_spring = SpringVec3::new(Vec3::ZERO, params);
    vec_spring.set_target(goal, MotionMode::Standard);
    for _ in 0..120 {
        let p = vec_spring.step(1.0 / 60.0, MotionMode::Standard);
        assert!(p.is_finite());
    }
    assert!((vec_spring.value - goal).length() < 0.02);

    // Easing curves hit exact endpoints and stay bounded.
    assert_eq!(exp_ease_out(0.0, 5.0), 0.0);
    assert_eq!(exp_ease_out(1.0, 5.0), 1.0);
    assert_eq!(cubic_bezier_eval(0.0, 0.16, 1.0, 0.3, 1.06), 0.0);
    assert_eq!(cubic_bezier_eval(1.0, 0.16, 1.0, 0.3, 1.06), 1.0);
    assert!((shortest_angle_delta_deg(175.0, -175.0) - 10.0).abs() < 1e-4);
}

#[test]
fn reduced_motion_instant_snap_and_stagger_sequence_caps_hold() {
    let presets = [
        KineticThemePreset::punk_cutout(),
        KineticThemePreset::painterly_serif(),
        KineticThemePreset::sticker_orbit(),
    ];

    // Under ReducedMotion, every preset snaps instantly with zero flash inversion.
    for preset in presets {
        let mut choreo = CameraChoreographer::new(preset, MotionMode::ReducedMotion);
        for tab in [MenuTabId::Equipment, MenuTabId::Stats, MenuTabId::Skills] {
            let sfx = choreo
                .request_transition(tab)
                .expect("reduced motion transition emits sfx");
            assert!(sfx.is_valid());
            assert!(choreo.is_idle());
            assert!(!choreo.is_flash_inverted());
            assert_eq!(choreo.wipe_progress, 1.0);
            let actual = choreo.current_shot();
            let expected = choreo.pose_table.landing_shot(tab);
            assert!((actual.orbit_yaw_deg - expected.orbit_yaw_deg).abs() < 1e-4);
        }
    }

    // Scalar & Vec3 springs snap immediately under ReducedMotion.
    let params = SpringParams::from_overshoot_and_settle_ms(0.06, 260.0);
    let mut scalar = SpringScalar::new(-10.0, params);
    scalar.set_target(77.0, MotionMode::ReducedMotion);
    assert_eq!(scalar.value, 77.0);
    assert_eq!(scalar.velocity, 0.0);

    let mut vec_spring = SpringVec3::new(Vec3::ZERO, params);
    vec_spring.set_target(Vec3::new(1.0, 2.0, 3.0), MotionMode::Standard);
    let snapped = vec_spring.step(0.016, MotionMode::ReducedMotion);
    assert_eq!(snapped, Vec3::new(1.0, 2.0, 3.0));
    assert_eq!(vec_spring.velocity, Vec3::ZERO);

    // Reduced-motion backdrop drift scales by REDUCED_MOTION_SPEED_SCALE.
    let std_drift = evaluate_halftone_drift(3.0, 0.4, MotionMode::Standard);
    let red_drift = evaluate_halftone_drift(3.0, 0.4, MotionMode::ReducedMotion);
    assert!((red_drift - std_drift * REDUCED_MOTION_SPEED_SCALE).abs() < 1e-5);
    assert_eq!(evaluate_wipe_progress(0.0, MotionMode::ReducedMotion), 0.0);
    assert_eq!(evaluate_wipe_progress(1.0, MotionMode::ReducedMotion), 1.0);

    // Stagger delay and total sequence duration bounds fail closed without overflow.
    assert_eq!(clamp_stagger_delay_ms_pure(u32::MAX), MAX_STAGGER_MS);
    assert_eq!(
        validate_stagger_delay_ms_pure(MAX_STAGGER_MS + 1),
        Err(KineticBoundError::StaggerDelayOutOfRange {
            delay_ms: MAX_STAGGER_MS + 1,
        })
    );
    assert_eq!(checked_stagger_offset_ms_pure(20, 500), Ok(MAX_SEQUENCE_MS));
    assert_eq!(
        checked_stagger_offset_ms_pure(u32::MAX, MAX_STAGGER_MS),
        Err(KineticBoundError::SequenceDurationExceeded {
            index: u32::MAX,
            delay_ms: MAX_STAGGER_MS,
        })
    );
    assert_eq!(
        clamped_stagger_offset_ms_pure(u32::MAX, MAX_STAGGER_MS),
        MAX_SEQUENCE_MS
    );
}

#[test]
fn skewed_uv_and_sfx_event_clamping_stay_safe_across_extremes() {
    // Zero skew leaves UV untouched; non-zero skew shifts X linearly with Y.
    assert_eq!(evaluate_skewed_uv([0.5, 0.5], 0.0, 0.0), [0.5, 0.5]);
    let skewed = evaluate_skewed_uv([0.5, 1.0], -0.25, 0.0);
    assert!((skewed[0] - 0.375).abs() < 1e-5);
    assert!(skewed[0].is_finite() && skewed[1].is_finite());

    // Extreme and non-finite SFX parameters clamp into safe valid ranges.
    let over = UiSfxEvent::new(UiSfxKind::ConfirmSlash, 9.0, 5.0);
    assert_eq!(over.pan, 1.0);
    assert_eq!(over.intensity, 1.0);
    assert!(over.is_valid());

    let under = UiSfxEvent::new(UiSfxKind::HoverTick, -9.0, -5.0);
    assert_eq!(under.pan, -1.0);
    assert_eq!(under.intensity, 0.0);
    assert!(under.is_valid());

    let non_finite = UiSfxEvent::new(UiSfxKind::BackCancel, f32::NAN, f32::INFINITY);
    assert_eq!(non_finite.pan, 0.0);
    assert_eq!(non_finite.intensity, 0.0);
    assert!(non_finite.is_valid());
}
