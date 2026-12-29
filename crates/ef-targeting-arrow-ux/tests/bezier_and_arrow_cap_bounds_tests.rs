//! Integration tests for `ef_targeting_arrow_ux::bezier_and_arrow_cap_bounds`.

use ef_targeting_arrow_ux::{
    ActiveArrowPoolState, ArrowViewportBounds, BezierControlPoints, DEFAULT_BEZIER_SEGMENTS,
    DEFAULT_MAX_ACTIVE_ARROWS, MAX_ACTIVE_ARROWS, MAX_BEZIER_SEGMENTS, MIN_ACTIVE_ARROWS,
    MIN_BEZIER_SEGMENTS, Point2i, TARGETING_ARROW_BOUNDS_KANI_HARNESS_COUNT,
    TargetingArrowBoundsError, clamp_active_arrows, clamp_bezier_segments, clamp_max_active_arrows,
};

#[test]
fn bezier_control_points_clamp_to_safe_viewport() {
    assert_eq!(TARGETING_ARROW_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        ArrowViewportBounds::new(100, 50, 0, 100),
        Err(TargetingArrowBoundsError::InvalidViewportBounds {
            min_x: 100,
            max_x: 50,
            min_y: 0,
            max_y: 100,
        })
    );

    let bounds = ArrowViewportBounds::standard_1440x900();
    let bezier = BezierControlPoints {
        p0: Point2i::new(i32::MIN, 120),
        p1: Point2i::new(400, i32::MAX),
        p2: Point2i::new(1_200, -50),
        p3: Point2i::new(2_500, 950),
    };
    let clamped = bezier.clamp_to_viewport(bounds);
    assert!(clamped.all_within(bounds));
    assert_eq!(clamped.p0, Point2i::new(0, 120));
    assert_eq!(clamped.p1, Point2i::new(400, 900));
    assert_eq!(clamped.p2, Point2i::new(1_200, 0));
    assert_eq!(clamped.p3, Point2i::new(1_440, 900));
    assert_eq!(clamped.clamp_to_viewport(bounds), clamped);
}

#[test]
fn segment_tessellation_and_arrow_cap_bounds_hold() {
    assert_eq!(clamp_bezier_segments(0), MIN_BEZIER_SEGMENTS);
    assert_eq!(clamp_bezier_segments(1), MIN_BEZIER_SEGMENTS);
    assert_eq!(
        clamp_bezier_segments(DEFAULT_BEZIER_SEGMENTS),
        DEFAULT_BEZIER_SEGMENTS
    );
    assert_eq!(clamp_bezier_segments(u32::MAX), MAX_BEZIER_SEGMENTS);

    assert_eq!(clamp_max_active_arrows(0), MIN_ACTIVE_ARROWS);
    assert_eq!(
        clamp_max_active_arrows(DEFAULT_MAX_ACTIVE_ARROWS),
        DEFAULT_MAX_ACTIVE_ARROWS
    );
    assert_eq!(clamp_max_active_arrows(u32::MAX), MAX_ACTIVE_ARROWS);
    assert_eq!(clamp_active_arrows(999, 8), 8);

    let pool = ActiveArrowPoolState::new(2);
    assert_eq!(
        pool.release_one(),
        Err(TargetingArrowBoundsError::NoActiveArrowToRelease)
    );
    let p1 = pool.acquire_one().expect("arrow 1");
    let p2 = p1.acquire_one().expect("arrow 2");
    assert_eq!(
        p2.acquire_one(),
        Err(TargetingArrowBoundsError::ArrowCapExceeded {
            active: 3,
            max_arrows: 2,
        })
    );
    let p1_again = p2.release_one().expect("release arrow");
    assert_eq!(p1_again.active, 1);
}
