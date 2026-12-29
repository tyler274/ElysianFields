//! G146.4 E2E QA suite for `ef-mobile-touch-shell`:
//! - Safe-area inset clamping across extreme notch/foldable viewports
//! - Minimum 44 px tap-target enforcement strictly inside safe area
//! - Drag-to-cast deadzone hysteresis and zero-dt / extreme swipe velocity guards

#![forbid(unsafe_code)]

use ef_mobile_touch_shell::touch_gesture_and_safe_area_bounds::{
    DragCastHysteresisConfig, clamp_safe_area_and_viewport_pure, clamp_swipe_velocity_pure,
    enforce_min_tap_target_pure, is_valid_tap_target_pure, safe_area_bounds_digest,
};
use ef_mobile_touch_shell::{MIN_THUMB_TARGET_PX, SafeAreaInsets, ScreenRect};

#[test]
fn safe_area_clamping_and_min_tap_target_hold_at_extremes() {
    let huge_insets = SafeAreaInsets {
        top_px: u32::MAX,
        right_px: u32::MAX,
        bottom_px: u32::MAX,
        left_px: u32::MAX,
    };
    let (clamped, safe) = clamp_safe_area_and_viewport_pure(390, 844, huge_insets);
    assert!(clamped.left_px.saturating_add(clamped.right_px) <= 390);
    assert!(clamped.top_px.saturating_add(clamped.bottom_px) <= 844);
    assert!(safe.width_px <= 390 && safe.height_px <= 844);

    let notch = SafeAreaInsets {
        top_px: 59,
        right_px: 0,
        bottom_px: 34,
        left_px: 0,
    };
    let (c_notch, s_notch) = clamp_safe_area_and_viewport_pure(390, 844, notch);
    assert_eq!(c_notch, notch);
    assert_eq!(s_notch.y_px, 59);
    assert_eq!(s_notch.height_px, 844 - 59 - 34);

    let tiny = ScreenRect {
        x_px: 0,
        y_px: 0,
        width_px: 8,
        height_px: 8,
    };
    let enforced = enforce_min_tap_target_pure(tiny, s_notch);
    assert!(enforced.width_px >= MIN_THUMB_TARGET_PX);
    assert!(enforced.height_px >= MIN_THUMB_TARGET_PX);
    assert!(is_valid_tap_target_pure(enforced, s_notch));

    let d1 = safe_area_bounds_digest(c_notch, s_notch);
    let d2 = safe_area_bounds_digest(c_notch, s_notch);
    assert_eq!(d1, d2);
}

#[test]
fn gesture_velocity_and_hysteresis_bounds_fail_closed() {
    assert_eq!(clamp_swipe_velocity_pure(500, 0, 8_000), 0);
    assert_eq!(clamp_swipe_velocity_pure(500, 100, 0), 0);
    assert_eq!(clamp_swipe_velocity_pure(u32::MAX, 1, 8_000), 8_000);
    assert_eq!(clamp_swipe_velocity_pure(100, 1_000, 8_000), 100);

    let inverted = DragCastHysteresisConfig {
        engage_px: 20,
        cancel_px: 90,
        cast_commit_px: 10,
        min_swipe_velocity_px_per_sec: 9_000,
        max_swipe_velocity_px_per_sec: 2_000,
    };
    let norm = inverted.normalized();
    assert!(norm.cancel_px <= norm.engage_px);
    assert!(norm.engage_px <= norm.cast_commit_px);
    assert!(norm.min_swipe_velocity_px_per_sec <= norm.max_swipe_velocity_px_per_sec);
}
