#![forbid(unsafe_code)]

use ef_live_window_bridge::{
    DEFAULT_DPI_SCALE_BPS, DEFAULT_EVENT_QUEUE_CAPACITY, DEFAULT_MAX_RETAINED_INTENTS,
    LIVE_WINDOW_BOUNDS_KANI_HARNESS_COUNT, MAX_DPI_SCALE_BPS, MAX_EVENT_QUEUE_CAPACITY,
    MAX_WINDOW_DIMENSION_PX, MIN_DPI_SCALE_BPS, MIN_EVENT_QUEUE_CAPACITY, MIN_WINDOW_DIMENSION_PX,
    WindowBridgeBoundsError, WindowResizeBounds, admit_events_bounded_pure,
    clamp_dpi_scale_bps_pure, clamp_event_queue_capacity_pure, clamp_window_dimension_pure,
    clamp_window_resize_pure, scaled_pixel_dimension_pure, validate_event_queue_capacity,
    validate_window_resize,
};

#[test]
fn event_queue_capacity_and_admission_conserve_events() {
    assert_eq!(DEFAULT_EVENT_QUEUE_CAPACITY, DEFAULT_MAX_RETAINED_INTENTS);
    assert_eq!(LIVE_WINDOW_BOUNDS_KANI_HARNESS_COUNT, 2);

    assert_eq!(clamp_event_queue_capacity_pure(0), MIN_EVENT_QUEUE_CAPACITY);
    assert_eq!(
        clamp_event_queue_capacity_pure(MAX_EVENT_QUEUE_CAPACITY + 999),
        MAX_EVENT_QUEUE_CAPACITY
    );
    assert_eq!(clamp_event_queue_capacity_pure(512), 512);

    assert!(validate_event_queue_capacity(0).is_err());
    assert!(validate_event_queue_capacity(MAX_EVENT_QUEUE_CAPACITY + 1).is_err());
    assert_eq!(validate_event_queue_capacity(256), Ok(256));

    // Normal partial fill.
    let a = admit_events_bounded_pure(200, 100, 256);
    assert!(a.invariants_hold());
    assert_eq!(a.accepted, 56);
    assert_eq!(a.dropped, 44);
    assert_eq!(a.new_len, 256);

    // Oversized prior_len and extreme request still conserve requested total.
    let b = admit_events_bounded_pure(usize::MAX, 1_000, 0);
    assert!(b.invariants_hold());
    assert_eq!(b.capacity, MIN_EVENT_QUEUE_CAPACITY);
    assert_eq!(b.prior_len, MIN_EVENT_QUEUE_CAPACITY);
    assert_eq!(b.accepted, 0);
    assert_eq!(b.dropped, 1_000);
    assert_eq!(b.new_len, MIN_EVENT_QUEUE_CAPACITY);
}

#[test]
fn window_resize_and_dpi_scale_bps_clamp_and_validate() {
    assert_eq!(clamp_window_dimension_pure(0), MIN_WINDOW_DIMENSION_PX);
    assert_eq!(clamp_window_dimension_pure(10_000), MAX_WINDOW_DIMENSION_PX);
    assert_eq!(clamp_dpi_scale_bps_pure(100), MIN_DPI_SCALE_BPS);
    assert_eq!(clamp_dpi_scale_bps_pure(99_999), MAX_DPI_SCALE_BPS);
    assert_eq!(clamp_dpi_scale_bps_pure(15_000), 15_000);

    let default_bounds = WindowResizeBounds::default();
    assert!(default_bounds.invariants_hold());
    assert_eq!(default_bounds.dpi_scale_bps, DEFAULT_DPI_SCALE_BPS);
    assert_eq!(default_bounds.logical_pixel_count_u64(), 1_280 * 720);
    assert_eq!(default_bounds.physical_width_px(), 1_280);
    assert_eq!(default_bounds.physical_height_px(), 720);

    let clamped = clamp_window_resize_pure(100, 20_000, 20_000);
    assert!(clamped.invariants_hold());
    assert_eq!(clamped.width_px, MIN_WINDOW_DIMENSION_PX);
    assert_eq!(clamped.height_px, MAX_WINDOW_DIMENSION_PX);
    assert_eq!(clamped.dpi_scale_bps, MAX_DPI_SCALE_BPS.min(20_000));
    assert_eq!(clamped.physical_width_px(), 640);
    assert_eq!(clamped.physical_height_px(), 15_360);

    assert_eq!(scaled_pixel_dimension_pure(321, 15_000), 482);
    assert_eq!(scaled_pixel_dimension_pure(7_680, 40_000), 30_720);
    assert_eq!(scaled_pixel_dimension_pure(320, 5_000), 160);

    assert_eq!(
        validate_window_resize(100, 720, 10_000),
        Err(WindowBridgeBoundsError::InvalidWindowDimension {
            axis: "width",
            requested: 100,
            min: MIN_WINDOW_DIMENSION_PX,
            max: MAX_WINDOW_DIMENSION_PX,
        })
    );
    assert_eq!(
        validate_window_resize(1_280, 9_000, 10_000),
        Err(WindowBridgeBoundsError::InvalidWindowDimension {
            axis: "height",
            requested: 9_000,
            min: MIN_WINDOW_DIMENSION_PX,
            max: MAX_WINDOW_DIMENSION_PX,
        })
    );
    assert_eq!(
        validate_window_resize(1_280, 720, 4_999),
        Err(WindowBridgeBoundsError::InvalidDpiScaleBps {
            requested: 4_999,
            min: MIN_DPI_SCALE_BPS,
            max: MAX_DPI_SCALE_BPS,
        })
    );
    assert_eq!(
        validate_window_resize(1_920, 1_080, 12_500),
        Ok(WindowResizeBounds {
            width_px: 1_920,
            height_px: 1_080,
            dpi_scale_bps: 12_500,
        })
    );
}
