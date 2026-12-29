//! Extended QA tests for `ef-targeting-arrow-ux` covering viewport clamping,
//! Bezier control-point bounds, arrow pool caps, invalid overlay guards, and
//! deterministic showcase rendering.

#![forbid(unsafe_code)]

use ef_targeting_arrow_ux::{
    ActiveArrowPoolState, ArrowViewportBounds, BezierControlPoints, MAX_ACTIVE_ARROWS,
    MAX_BEZIER_SEGMENTS, MAX_VIEWPORT_COORD, MIN_BEZIER_SEGMENTS, MIN_VIEWPORT_COORD, Point2i,
    TargetingArrowBoundsError, clamp_bezier_segments, clamp_point_to_viewport,
    showcase_targeting_arrow_ux,
};

#[test]
fn viewport_and_bezier_control_points_clamp_extreme_coordinates() {
    assert!(matches!(
        ArrowViewportBounds::new(500, 100, 0, 500),
        Err(TargetingArrowBoundsError::InvalidViewportBounds { .. })
    ));

    let full = ArrowViewportBounds::new(i32::MIN, i32::MAX, i32::MIN, i32::MAX)
        .expect("extreme bounds clamp cleanly");
    assert_eq!(full.min_x, MIN_VIEWPORT_COORD);
    assert_eq!(full.max_x, MAX_VIEWPORT_COORD);
    assert_eq!(full.min_y, MIN_VIEWPORT_COORD);
    assert_eq!(full.max_y, MAX_VIEWPORT_COORD);

    let pts = BezierControlPoints {
        p0: Point2i::new(i32::MIN, i32::MAX),
        p1: Point2i::new(-99_999, 99_999),
        p2: Point2i::new(100, 200),
        p3: Point2i::new(i32::MAX, i32::MIN),
    };
    let clamped = pts.clamp_to_viewport(ArrowViewportBounds::standard_1440x900());
    assert!(clamped.all_within(ArrowViewportBounds::standard_1440x900()));
    assert_eq!(
        clamp_point_to_viewport(
            Point2i::new(i32::MAX, i32::MIN),
            ArrowViewportBounds::standard_1440x900()
        ),
        Point2i::new(1_440, 0)
    );

    assert_eq!(clamp_bezier_segments(0), MIN_BEZIER_SEGMENTS);
    assert_eq!(clamp_bezier_segments(u32::MAX), MAX_BEZIER_SEGMENTS);
}

#[test]
fn arrow_pool_enforces_cap_and_underflow_guards() {
    let mut pool = ActiveArrowPoolState::new(u32::MAX);
    assert_eq!(pool.max_arrows, MAX_ACTIVE_ARROWS);
    assert!(matches!(
        pool.release_one(),
        Err(TargetingArrowBoundsError::NoActiveArrowToRelease)
    ));
    for _ in 0..MAX_ACTIVE_ARROWS {
        pool = pool.acquire_one().expect("slot fits");
    }
    assert!(matches!(
        pool.acquire_one(),
        Err(TargetingArrowBoundsError::ArrowCapExceeded { .. })
    ));
}

#[test]
fn targeting_showcase_is_deterministic() {
    let a = showcase_targeting_arrow_ux();
    let b = showcase_targeting_arrow_ux();
    assert_eq!(a, b);
    assert_eq!(a.digest_hex, b.digest_hex);
}
