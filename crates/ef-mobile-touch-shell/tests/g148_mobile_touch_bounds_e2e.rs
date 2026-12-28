//! Clean-room E2E tests for mobile touch target floors (`>= 44dp`), safe-area insets,
//! mirrored RTL/left-handed layout containment, and gesture hysteresis bounds.

#![forbid(unsafe_code)]

use ef_mobile_touch_shell::{
    DEFAULT_MAX_PAN_PX, DragCastDecision, DragCastHysteresisConfig, DragCastPhase, Handedness,
    MAX_SWIPE_VELOCITY_PX_PER_SEC, MIN_THUMB_TARGET_PX, PinchZoomCameraState, SafeAreaInsets,
    ScreenRect, ViewportMetrics, clamp_rect_into_safe_area_pure, clamp_safe_area_and_viewport_pure,
    clamp_swipe_velocity_pure, compute_responsive_layout, enforce_min_tap_target_pure,
    is_valid_tap_target_pure, safe_area_bounds_digest, step_drag_cast_hysteresis_pure,
};

#[test]
fn g148_touch_targets_safe_areas_and_handedness_mirroring() {
    let viewports = [
        // Portrait phone with notch and home indicator.
        ViewportMetrics {
            width_px: 1080,
            height_px: 2400,
            dpi_scale_bps: 26_250,
            insets: SafeAreaInsets {
                top_px: 120,
                right_px: 16,
                bottom_px: 80,
                left_px: 16,
            },
            hinge_width_px: 0,
        },
        // Landscape phone.
        ViewportMetrics {
            width_px: 2400,
            height_px: 1080,
            dpi_scale_bps: 26_250,
            insets: SafeAreaInsets {
                top_px: 0,
                right_px: 80,
                bottom_px: 48,
                left_px: 120,
            },
            hinge_width_px: 0,
        },
        // Tablet.
        ViewportMetrics {
            width_px: 2048,
            height_px: 1536,
            dpi_scale_bps: 20_000,
            insets: SafeAreaInsets::default(),
            hinge_width_px: 0,
        },
        // Foldable unfolded with center hinge.
        ViewportMetrics {
            width_px: 1812,
            height_px: 2176,
            dpi_scale_bps: 25_000,
            insets: SafeAreaInsets::default(),
            hinge_width_px: 16,
        },
    ];

    for vp in viewports {
        let right = compute_responsive_layout(vp, Handedness::RightHanded).expect("right layout");
        let left = compute_responsive_layout(vp, Handedness::LeftHanded).expect("left layout");

        assert!(right.min_touch_target_px >= MIN_THUMB_TARGET_PX);
        assert!(left.min_touch_target_px >= MIN_THUMB_TARGET_PX);
        assert_eq!(right.safe_rect, left.safe_rect);

        // Mirrored handedness / RTL flips horizontal placement while staying strictly inside safe_rect.
        assert_ne!(right.phase_ring_bounds.x_px, left.phase_ring_bounds.x_px);
        assert!(right.phase_ring_bounds.x_px >= right.safe_rect.x_px);
        assert!(left.phase_ring_bounds.x_px >= left.safe_rect.x_px);
        assert!(
            right.phase_ring_bounds.x_px + right.phase_ring_bounds.width_px as i32
                <= right.safe_rect.x_px + right.safe_rect.width_px as i32
        );
        assert!(
            left.phase_ring_bounds.x_px + left.phase_ring_bounds.width_px as i32
                <= left.safe_rect.x_px + left.safe_rect.width_px as i32
        );

        let enforced = enforce_min_tap_target_pure(
            ScreenRect {
                x_px: 0,
                y_px: 0,
                width_px: 4,
                height_px: 4,
            },
            right.safe_rect,
        );
        assert!(is_valid_tap_target_pure(enforced, right.safe_rect));
    }

    // Extreme overflow / negative coordinate guards.
    let (extreme_insets, extreme_safe) = clamp_safe_area_and_viewport_pure(
        u32::MAX,
        u32::MAX,
        SafeAreaInsets {
            top_px: u32::MAX,
            right_px: u32::MAX,
            bottom_px: u32::MAX,
            left_px: u32::MAX,
        },
    );
    assert!(extreme_safe.x_px >= 0 && extreme_safe.y_px >= 0);
    let clamped = clamp_rect_into_safe_area_pure(
        ScreenRect {
            x_px: -9_999,
            y_px: -9_999,
            width_px: u32::MAX,
            height_px: u32::MAX,
        },
        extreme_safe,
    );
    assert_eq!(clamped.width_px, extreme_safe.width_px);
    assert_eq!(
        safe_area_bounds_digest(extreme_insets, extreme_safe),
        safe_area_bounds_digest(extreme_insets, extreme_safe)
    );
}

#[test]
fn g148_gesture_thresholds_and_camera_bounds_deterministic() {
    assert_eq!(
        clamp_swipe_velocity_pure(10_000, 0, MAX_SWIPE_VELOCITY_PX_PER_SEC),
        0
    );
    assert_eq!(
        clamp_swipe_velocity_pure(u32::MAX, 1, MAX_SWIPE_VELOCITY_PX_PER_SEC),
        MAX_SWIPE_VELOCITY_PX_PER_SEC
    );

    let cfg = DragCastHysteresisConfig::default();
    let (p1, d1) = step_drag_cast_hysteresis_pure(DragCastPhase::Idle, 180, 100, false, cfg);
    let (p2, d2) = step_drag_cast_hysteresis_pure(p1, 180, 100, true, cfg);
    assert_eq!(
        (p1, d1),
        (DragCastPhase::CastArmed, DragCastDecision::ArmCast)
    );
    assert_eq!(
        (p2, d2),
        (DragCastPhase::Idle, DragCastDecision::CommitCast)
    );

    let cam =
        PinchZoomCameraState::with_bounds(7_500, 25_000, DEFAULT_MAX_PAN_PX, DEFAULT_MAX_PAN_PX)
            .expect("valid camera");
    assert!(cam.current_zoom_bps >= cam.min_zoom_bps);
    assert!(cam.current_zoom_bps <= cam.max_zoom_bps);
    assert!(PinchZoomCameraState::with_bounds(20_000, 10_000, 100, 100).is_err());
    assert!(PinchZoomCameraState::with_bounds(7_500, 25_000, -10, 100).is_err());
}
