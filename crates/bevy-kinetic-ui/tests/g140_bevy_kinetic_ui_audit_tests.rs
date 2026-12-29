//! Focused audit regression tests for `bevy-kinetic-ui` covering non-finite
//! spring/easing/uniform guards, bounded `pending_sfx` queueing, `f32::MAX`
//! tick recovery, and pure-ASCII source hygiene.
#![forbid(unsafe_code)]

use bevy_kinetic_ui::{
    CameraChoreographer, KineticThemeStyle, MenuTabId, MotionMode, SpringParams, cubic_bezier_eval,
    damping_ratio_from_overshoot, evaluate_halftone_drift, evaluate_skewed_uv,
    evaluate_wipe_progress, exp_ease_out, overshoot_ratio, settle_time_ms,
    shortest_angle_delta_deg,
};

#[test]
fn spring_and_easing_helpers_reject_non_finite_inputs() {
    assert_eq!(overshoot_ratio(f32::NAN), 0.0);
    assert_eq!(damping_ratio_from_overshoot(f32::NAN), 1.0);
    assert_eq!(settle_time_ms(f32::NAN, 0.5), 0.0);
    assert_eq!(settle_time_ms(10.0, f32::INFINITY), 0.0);
    assert_eq!(exp_ease_out(f32::NAN, 4.0), 0.0);
    assert!(exp_ease_out(0.5, f32::NAN).is_finite());
    assert_eq!(cubic_bezier_eval(f32::NAN, 0.2, 0.4, 0.8, 1.0), 0.0);
    assert!(cubic_bezier_eval(0.5, f32::NAN, f32::INFINITY, 0.8, f32::NEG_INFINITY).is_finite());
    assert_eq!(shortest_angle_delta_deg(f32::NAN, 90.0), 0.0);

    let params = SpringParams::from_stiffness_damping(f32::NAN, f32::INFINITY);
    let (d, v) = params.step_relative(f32::NAN, 1.0, 0.016);
    assert_eq!((d, v), (0.0, 0.0));
}

#[test]
fn uniforms_cpu_evaluators_and_camera_sfx_queue_stay_bounded() {
    assert_eq!(evaluate_skewed_uv([f32::NAN, 0.5], 0.2, 0.1), [0.5, 0.5]);
    assert_eq!(
        evaluate_halftone_drift(f32::MAX, f32::MAX, MotionMode::Standard),
        0.0
    );
    assert_eq!(
        evaluate_wipe_progress(f32::NAN, MotionMode::ReducedMotion),
        0.0
    );

    let mut cam =
        CameraChoreographer::new(KineticThemeStyle::PunkCutout.preset(), MotionMode::Standard);
    let tabs = [
        MenuTabId::Stats,
        MenuTabId::Equipment,
        MenuTabId::Root,
        MenuTabId::Skills,
    ];
    for i in 0..100 {
        let _ = cam.request_transition(tabs[i % tabs.len()]);
    }
    let drained = cam.drain_sfx();
    assert!(drained.len() <= 64, "pending_sfx grew to {}", drained.len());

    let _ = cam.request_transition(MenuTabId::Stats);
    cam.tick(f32::MAX);
    assert!(cam.is_idle());
    assert_eq!(cam.wipe_progress, 1.0);
}

#[test]
fn bevy_kinetic_ui_source_tree_is_pure_ascii() {
    let sources = [
        ("camera.rs", include_str!("../src/camera.rs")),
        ("events.rs", include_str!("../src/events.rs")),
        ("lib.rs", include_str!("../src/lib.rs")),
        ("spring.rs", include_str!("../src/spring.rs")),
        (
            "spring_and_stagger_bounds.rs",
            include_str!("../src/spring_and_stagger_bounds.rs"),
        ),
        ("theme.rs", include_str!("../src/theme.rs")),
        ("uniforms.rs", include_str!("../src/uniforms.rs")),
    ];
    for (name, src) in sources {
        assert!(src.is_ascii(), "non-ASCII byte in src/{name}");
    }
}
