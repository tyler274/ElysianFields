use ef_mobile_touch_shell::arena_mobile_gestures::MIN_THUMB_TARGET_PX;
use ef_mobile_touch_shell::layout::{SafeAreaInsets, ScreenRect};
use ef_mobile_touch_shell::touch_gesture_and_safe_area_bounds::{
    DragCastDecision, DragCastHysteresisConfig, DragCastPhase, MAX_SWIPE_VELOCITY_PX_PER_SEC,
    TOUCH_SAFE_AREA_BOUNDS_KANI_HARNESS_COUNT, clamp_safe_area_and_viewport_pure,
    clamp_swipe_velocity_pure, enforce_min_tap_target_pure, is_valid_tap_target_pure,
    safe_area_bounds_digest, step_drag_cast_hysteresis_pure,
};

#[test]
fn safe_area_clamping_and_44px_tap_targets_hold_on_extreme_viewports() {
    assert_eq!(TOUCH_SAFE_AREA_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MIN_THUMB_TARGET_PX, 44);

    let notch = SafeAreaInsets {
        top_px: 141,
        right_px: 0,
        bottom_px: 102,
        left_px: 0,
    };
    let (clamped, safe) = clamp_safe_area_and_viewport_pure(1_170, 2_532, notch);
    assert_eq!(clamped, notch);
    assert_eq!(safe.x_px, 0);
    assert_eq!(safe.y_px, 141);
    assert_eq!(safe.width_px, 1_170);
    assert_eq!(safe.height_px, 2_289);
    assert_ne!(safe_area_bounds_digest(clamped, safe), 0);

    let tiny_btn = ScreenRect {
        x_px: 2,
        y_px: 10,
        width_px: 12,
        height_px: 12,
    };
    let fixed = enforce_min_tap_target_pure(tiny_btn, safe);
    assert_eq!(fixed.width_px, 44);
    assert_eq!(fixed.height_px, 44);
    assert!(is_valid_tap_target_pure(fixed, safe));

    let absurd_insets = SafeAreaInsets {
        top_px: u32::MAX,
        right_px: u32::MAX,
        bottom_px: u32::MAX,
        left_px: u32::MAX,
    };
    let (clamped_tiny, safe_tiny) = clamp_safe_area_and_viewport_pure(30, 20, absurd_insets);
    assert!(clamped_tiny.left_px + clamped_tiny.right_px <= 30);
    assert!(clamped_tiny.top_px + clamped_tiny.bottom_px <= 20);
    let clamped_btn = enforce_min_tap_target_pure(tiny_btn, safe_tiny);
    assert!(is_valid_tap_target_pure(clamped_btn, safe_tiny));
}

#[test]
fn drag_to_cast_hysteresis_deadband_and_swipe_velocity_bounds() {
    let cfg = DragCastHysteresisConfig::default();

    assert_eq!(
        clamp_swipe_velocity_pure(100, 0, MAX_SWIPE_VELOCITY_PX_PER_SEC),
        0
    );
    assert_eq!(
        clamp_swipe_velocity_pure(u32::MAX, 1, MAX_SWIPE_VELOCITY_PX_PER_SEC),
        MAX_SWIPE_VELOCITY_PX_PER_SEC
    );
    assert_eq!(
        clamp_swipe_velocity_pure(100, 200, MAX_SWIPE_VELOCITY_PX_PER_SEC),
        500
    );

    // Inside [12, 24) deadband: Idle stays Idle, Dragging holds Dragging.
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::Idle, 18, 50, false, cfg),
        (DragCastPhase::Idle, DragCastDecision::StayIdle)
    );
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::Idle, 24, 50, false, cfg),
        (DragCastPhase::Dragging, DragCastDecision::BeginDrag)
    );
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::Dragging, 18, 50, false, cfg),
        (DragCastPhase::Dragging, DragCastDecision::HoldHysteresis)
    );
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::Dragging, 11, 50, false, cfg),
        (DragCastPhase::Idle, DragCastDecision::CancelToIdle)
    );

    // Arm and release checks.
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::Dragging, 120, 200, false, cfg),
        (DragCastPhase::CastArmed, DragCastDecision::ArmCast)
    );
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::CastArmed, 120, 0, true, cfg),
        (DragCastPhase::Idle, DragCastDecision::RejectVelocity)
    );
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::CastArmed, 120, 2_000, true, cfg),
        (DragCastPhase::Idle, DragCastDecision::RejectVelocity)
    );
    assert_eq!(
        step_drag_cast_hysteresis_pure(DragCastPhase::CastArmed, 120, 200, true, cfg),
        (DragCastPhase::Idle, DragCastDecision::CommitCast)
    );
}
