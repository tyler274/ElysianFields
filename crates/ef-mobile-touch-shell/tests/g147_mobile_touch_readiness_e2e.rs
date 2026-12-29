#![forbid(unsafe_code)]

use ef_mobile_touch_shell::{
    DragCastDecision, DragCastHysteresisConfig, DragCastPhase, Handedness, LayoutBreakpoint,
    MIN_THUMB_TARGET_PX, SafeAreaInsets, ScreenRect, ViewportMetrics,
    clamp_safe_area_and_viewport_pure, clamp_swipe_velocity_pure, compute_responsive_layout,
    enforce_min_tap_target_pure, is_valid_tap_target_pure, step_drag_cast_hysteresis_pure,
};

#[test]
fn responsive_layouts_cover_android_portrait_landscape_tablet_and_foldable() {
    let portrait = ViewportMetrics {
        width_px: 1080,
        height_px: 2400,
        dpi_scale_bps: 26_250,
        insets: SafeAreaInsets {
            top_px: 108,
            right_px: 0,
            bottom_px: 64,
            left_px: 0,
        },
        hinge_width_px: 0,
    };
    let lp_r = compute_responsive_layout(portrait, Handedness::RightHanded).expect("portrait R");
    let lp_l = compute_responsive_layout(portrait, Handedness::LeftHanded).expect("portrait L");
    assert_eq!(lp_r.breakpoint, LayoutBreakpoint::PhonePortrait);
    assert!(lp_r.min_touch_target_px >= MIN_THUMB_TARGET_PX);
    assert_ne!(lp_r.phase_ring_bounds.x_px, lp_l.phase_ring_bounds.x_px);
    assert!(lp_r.safe_rect.y_px >= 108);

    let landscape = ViewportMetrics {
        width_px: 2400,
        height_px: 1080,
        dpi_scale_bps: 26_250,
        insets: SafeAreaInsets {
            top_px: 0,
            right_px: 64,
            bottom_px: 48,
            left_px: 108,
        },
        hinge_width_px: 0,
    };
    let ll = compute_responsive_layout(landscape, Handedness::RightHanded).expect("landscape");
    assert_eq!(ll.breakpoint, LayoutBreakpoint::PhoneLandscape);
    assert!(ll.min_touch_target_px >= MIN_THUMB_TARGET_PX);
    assert!(ll.safe_rect.x_px >= 108);

    let tablet = ViewportMetrics {
        width_px: 2048,
        height_px: 1536,
        dpi_scale_bps: 20_000,
        insets: SafeAreaInsets::default(),
        hinge_width_px: 0,
    };
    let lt = compute_responsive_layout(tablet, Handedness::RightHanded).expect("tablet");
    assert_eq!(lt.breakpoint, LayoutBreakpoint::Tablet);
    assert!(lt.min_touch_target_px >= MIN_THUMB_TARGET_PX);

    let foldable = ViewportMetrics {
        width_px: 1812,
        height_px: 2176,
        dpi_scale_bps: 25_000,
        insets: SafeAreaInsets::default(),
        hinge_width_px: 12,
    };
    let lf = compute_responsive_layout(foldable, Handedness::RightHanded).expect("foldable");
    assert_eq!(lf.breakpoint, LayoutBreakpoint::FoldableUnfolded);
    assert!(lf.min_touch_target_px >= MIN_THUMB_TARGET_PX);
}

#[test]
fn tap_target_floor_safe_area_and_gesture_disambiguation_hold_at_extremes() {
    let (_, safe) = clamp_safe_area_and_viewport_pure(
        1080,
        2400,
        SafeAreaInsets {
            top_px: 100,
            right_px: 20,
            bottom_px: 80,
            left_px: 20,
        },
    );
    let tiny = ScreenRect {
        x_px: 5,
        y_px: 5,
        width_px: 1,
        height_px: 1,
    };
    let enforced = enforce_min_tap_target_pure(tiny, safe);
    assert!(enforced.width_px >= MIN_THUMB_TARGET_PX);
    assert!(enforced.height_px >= MIN_THUMB_TARGET_PX);
    assert!(is_valid_tap_target_pure(enforced, safe));

    let (_, extreme_safe) = clamp_safe_area_and_viewport_pure(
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

    assert_eq!(clamp_swipe_velocity_pure(u32::MAX, 0, 8_000), 0);
    assert_eq!(clamp_swipe_velocity_pure(u32::MAX, 1, 8_000), 8_000);

    let cfg = DragCastHysteresisConfig::default();
    let (armed, d1) = step_drag_cast_hysteresis_pure(DragCastPhase::Idle, 200, 120, false, cfg);
    assert_eq!(armed, DragCastPhase::CastArmed);
    assert_eq!(d1, DragCastDecision::ArmCast);
    let (disarmed, d2) = step_drag_cast_hysteresis_pure(armed, 20, 120, false, cfg);
    assert_eq!(disarmed, DragCastPhase::Dragging);
    assert_eq!(d2, DragCastDecision::HoldHysteresis);
    let (idle, d3) = step_drag_cast_hysteresis_pure(disarmed, 0, 120, false, cfg);
    assert_eq!(idle, DragCastPhase::Idle);
    assert_eq!(d3, DragCastDecision::CancelToIdle);
}
