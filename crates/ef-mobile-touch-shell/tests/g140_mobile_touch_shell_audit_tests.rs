#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-mobile-touch-shell`.

use ef_mobile_touch_shell::{
    ExplainerDrawerController, ExplainerDrawerInput, ExplainerDrawerState, GestureConfig,
    GestureRecognizer, Handedness, PinchZoomCameraState, RecognizedGesture, SafeAreaInsets,
    ScreenRect, TouchEvent, ViewportMetrics, ZoomLayer, clamp_rect_into_safe_area_pure,
    compute_responsive_layout, enforce_min_tap_target_pure,
    trig::{cos_bps, distance_px},
};

#[test]
fn trig_distance_and_cos_handle_i32_extremes() {
    let d_x = distance_px(i32::MIN, 0, i32::MAX, 0);
    assert_eq!(d_x, u32::MAX);

    let d_diag = distance_px(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
    assert_eq!(d_diag, u32::MAX);

    // i32::MAX must not overflow or panic in cos_bps(ddeg + 900).
    let c = cos_bps(i32::MAX);
    assert!((-10_000..=10_000).contains(&c));
}

#[test]
fn camera_and_gesture_survive_tampered_bounds_and_huge_dt() {
    let mut cam = PinchZoomCameraState::default();
    cam.max_pan_x_px = i32::MIN;
    cam.max_pan_y_px = i32::MIN;
    cam.set_pan_clamped(100, -100);
    assert_eq!(cam.pan_x_px, 0);
    assert_eq!(cam.pan_y_px, 0);

    cam.min_zoom_bps = 20_000;
    cam.max_zoom_bps = 10_000;
    cam.step_towards_target(5_000);
    assert!(cam.current_zoom_bps >= 20_000);

    // Swipe-up with dt > i64::MAX must yield non-negative velocity.
    let mut fsm = GestureRecognizer::new(GestureConfig::default()).expect("default gesture cfg");
    let _ = fsm.handle_event(TouchEvent::Down {
        pointer_id: 1,
        x_px: 200,
        y_px: 600,
        timestamp_ms: 0,
        target_id: "card-1".to_owned(),
        layer: ZoomLayer::Battlefield,
    });
    let gesture = fsm.handle_event(TouchEvent::Up {
        pointer_id: 1,
        x_px: 200,
        y_px: 400,
        timestamp_ms: u64::MAX,
    });
    assert!(matches!(
        gesture,
        Some(RecognizedGesture::SwipeUpCast {
            velocity_px_per_sec,
            ..
        }) if velocity_px_per_sec >= 0
    ));
}

#[test]
fn layout_safe_area_and_drawer_handle_extreme_dimensions() {
    for (w, h, hinge) in [
        (300_000_000_u32, 600_000_000_u32, 0_u32),
        (600_000_000_u32, 300_000_000_u32, 0_u32),
        (500_000_000_u32, 500_000_000_u32, 40_u32),
        (400_000_000_u32, 250_000_000_u32, 0_u32),
    ] {
        let vp = ViewportMetrics {
            width_px: w,
            height_px: h,
            dpi_scale_bps: 20_000,
            hinge_width_px: hinge,
            insets: SafeAreaInsets::default(),
        };
        let layout = compute_responsive_layout(vp, Handedness::RightHanded)
            .expect("large viewport should not overflow u32");
        assert!(layout.safe_rect.width_px > 0);
        assert!(layout.safe_rect.height_px > 0);
    }

    // Wide safe rect > i32::MAX must not wrap negative and panic in clamp().
    let huge_safe = ScreenRect {
        x_px: 0,
        y_px: 0,
        width_px: u32::MAX,
        height_px: u32::MAX,
    };
    let raw = ScreenRect {
        x_px: -50,
        y_px: 100,
        width_px: 10,
        height_px: 10,
    };
    let clamped = clamp_rect_into_safe_area_pure(raw, huge_safe);
    assert_eq!(clamped.x_px, 0);
    assert_eq!(clamped.y_px, 100);
    let expanded = enforce_min_tap_target_pure(raw, huge_safe);
    assert!(expanded.width_px >= 44 && expanded.height_px >= 44);

    // Negative deserialized drag_detent_threshold_px must not panic on negation.
    let mut drawer = ExplainerDrawerController {
        state: ExplainerDrawerState::Half,
        drag_detent_threshold_px: i32::MIN,
        ..Default::default()
    };
    drawer.apply(ExplainerDrawerInput::VerticalDrag { delta_y_px: -10 });
    assert_eq!(drawer.state, ExplainerDrawerState::Expanded);
}
