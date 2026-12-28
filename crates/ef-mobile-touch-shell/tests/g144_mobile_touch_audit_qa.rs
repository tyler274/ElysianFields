#![forbid(unsafe_code)]

use ef_mobile_touch_shell::{
    DEFAULT_MAX_PAN_PX, DragCastDecision, DragCastHysteresisConfig, DragCastPhase,
    MAX_SWIPE_VELOCITY_PX_PER_SEC, MIN_THUMB_TARGET_PX, PinchZoomCameraState, SafeAreaInsets,
    ScreenRect, clamp_rect_into_safe_area_pure, clamp_safe_area_and_viewport_pure,
    clamp_swipe_velocity_pure, enforce_min_tap_target_pure, is_valid_tap_target_pure,
    safe_area_bounds_digest, step_drag_cast_hysteresis_pure,
};

#[test]
fn safe_area_insets_and_min_tap_target_stay_contained_at_extremes() {
    let extreme = SafeAreaInsets {
        top_px: u32::MAX,
        right_px: u32::MAX,
        bottom_px: u32::MAX,
        left_px: u32::MAX,
    };
    let (clamped, safe) = clamp_safe_area_and_viewport_pure(u32::MAX, u32::MAX, extreme);
    assert!(u64::from(clamped.left_px) + u64::from(clamped.right_px) <= i32::MAX as u64);
    assert!(u64::from(clamped.top_px) + u64::from(clamped.bottom_px) <= i32::MAX as u64);
    assert!(safe.x_px >= 0 && safe.y_px >= 0);

    let standard_safe = clamp_safe_area_and_viewport_pure(
        1080,
        2400,
        SafeAreaInsets {
            top_px: 120,
            right_px: 20,
            bottom_px: 80,
            left_px: 20,
        },
    )
    .1;
    let tiny = ScreenRect {
        x_px: 0,
        y_px: 0,
        width_px: 10,
        height_px: 10,
    };
    let enforced = enforce_min_tap_target_pure(tiny, standard_safe);
    assert!(enforced.width_px >= MIN_THUMB_TARGET_PX);
    assert!(enforced.height_px >= MIN_THUMB_TARGET_PX);
    assert!(is_valid_tap_target_pure(enforced, standard_safe));

    let clamped_rect = clamp_rect_into_safe_area_pure(
        ScreenRect {
            x_px: -500,
            y_px: 9_999,
            width_px: 5_000,
            height_px: 5_000,
        },
        standard_safe,
    );
    assert_eq!(clamped_rect.width_px, standard_safe.width_px);
    assert_eq!(clamped_rect.height_px, standard_safe.height_px);
    assert_eq!(
        safe_area_bounds_digest(extreme, safe),
        safe_area_bounds_digest(extreme, safe)
    );
}

#[test]
fn drag_cast_hysteresis_zero_dt_and_camera_bounds_fail_closed() {
    assert_eq!(
        clamp_swipe_velocity_pure(500, 0, MAX_SWIPE_VELOCITY_PX_PER_SEC),
        0
    );
    assert_eq!(
        clamp_swipe_velocity_pure(u32::MAX, 1, MAX_SWIPE_VELOCITY_PX_PER_SEC),
        MAX_SWIPE_VELOCITY_PX_PER_SEC
    );

    let cfg = DragCastHysteresisConfig::default();
    let (phase, decision) =
        step_drag_cast_hysteresis_pure(DragCastPhase::CastArmed, 150, 0, true, cfg);
    assert_eq!(phase, DragCastPhase::Idle);
    assert_eq!(decision, DragCastDecision::RejectVelocity);

    let (armed, arm_dec) =
        step_drag_cast_hysteresis_pure(DragCastPhase::Idle, 150, 100, false, cfg);
    assert_eq!(armed, DragCastPhase::CastArmed);
    assert_eq!(arm_dec, DragCastDecision::ArmCast);

    let (after_commit, commit_dec) = step_drag_cast_hysteresis_pure(armed, 150, 100, true, cfg);
    assert_eq!(after_commit, DragCastPhase::Idle);
    assert_eq!(commit_dec, DragCastDecision::CommitCast);

    let cam =
        PinchZoomCameraState::with_bounds(7_500, 25_000, DEFAULT_MAX_PAN_PX, DEFAULT_MAX_PAN_PX)
            .expect("valid camera");
    assert!(cam.current_zoom_bps >= cam.min_zoom_bps);
    assert!(cam.current_zoom_bps <= cam.max_zoom_bps);
    assert!(PinchZoomCameraState::with_bounds(0, 25_000, 100, 100).is_err());
    assert!(PinchZoomCameraState::with_bounds(10_000, 5_000, 100, 100).is_err());
    assert!(PinchZoomCameraState::with_bounds(7_500, 25_000, -1, 100).is_err());
}
