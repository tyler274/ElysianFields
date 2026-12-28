#![forbid(unsafe_code)]

use ef_live_window_bridge::{
    BridgeFrameState, BridgeInputEvent, BridgeInputQueue, BridgeInputRouter, BridgePointerEvent,
    BridgeTelemetry, MAX_DPI_SCALE_BPS, MAX_EVENT_QUEUE_CAPACITY, MAX_WINDOW_DIMENSION_PX,
    MIN_DPI_SCALE_BPS, MIN_WINDOW_DIMENSION_PX, PointerButtonKind, PointerHitboxTable,
    admit_events_bounded_pure, clamp_window_resize_pure, scaled_pixel_dimension_pure,
};

#[test]
fn pointer_router_sanitizes_extreme_and_non_finite_coordinates() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let hitboxes = PointerHitboxTable::stacked_defaults(frame.legal_actions.len());
    let mut telemetry = BridgeTelemetry::default();

    for coord in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mv = router
            .route(
                BridgeInputEvent::Pointer(BridgePointerEvent::Move { x: coord, y: 10.0 }),
                &mut frame,
                &hitboxes,
                &mut telemetry,
            )
            .expect("route move");
        assert!(mv.is_none());

        let wh = router
            .route(
                BridgeInputEvent::Pointer(BridgePointerEvent::Wheel { delta_y: coord }),
                &mut frame,
                &hitboxes,
                &mut telemetry,
            )
            .expect("route wheel");
        assert!(wh.is_none());
    }

    let click = router
        .route(
            BridgeInputEvent::Pointer(BridgePointerEvent::Click {
                x: f32::MAX,
                y: f32::NAN,
                button: PointerButtonKind::Primary,
            }),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("route click");
    assert!(click.is_some());
}

#[test]
fn resize_dpi_and_queue_bounds_prevent_overflow() {
    let min_resize = clamp_window_resize_pure(0, 0, 0);
    assert_eq!(min_resize.width_px, MIN_WINDOW_DIMENSION_PX);
    assert_eq!(min_resize.height_px, MIN_WINDOW_DIMENSION_PX);
    assert_eq!(min_resize.dpi_scale_bps, MIN_DPI_SCALE_BPS);
    assert!(min_resize.invariants_hold());

    let max_resize = clamp_window_resize_pure(u32::MAX, u32::MAX, u32::MAX);
    assert_eq!(max_resize.width_px, MAX_WINDOW_DIMENSION_PX);
    assert_eq!(max_resize.height_px, MAX_WINDOW_DIMENSION_PX);
    assert_eq!(max_resize.dpi_scale_bps, MAX_DPI_SCALE_BPS);
    assert!(max_resize.invariants_hold());

    let phys = scaled_pixel_dimension_pure(u32::MAX, u32::MAX);
    assert!(phys > 0);

    let admitted = admit_events_bounded_pure(MAX_EVENT_QUEUE_CAPACITY, usize::MAX, 100);
    assert!(admitted.invariants_hold());

    let mut q = BridgeInputQueue::with_capacity(4);
    for _ in 0..10 {
        q.push(BridgeInputEvent::Pointer(BridgePointerEvent::Move {
            x: 1.0,
            y: 2.0,
        }));
    }
    assert!(q.len() <= 4);
}
