#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-live-window-bridge` covering pointer NaN/Inf
//! sanitization, event queue conservation, resize/DPI bounds, and 0 ms skip priority.

use ef_live_window_bridge::{
    BridgeActionIntent, BridgeFrameState, BridgeInputEvent, BridgeInputQueue, BridgeInputRouter,
    BridgePointerEvent, BridgeTelemetry, MAX_DPI_SCALE_BPS, MAX_EVENT_QUEUE_CAPACITY,
    MAX_WINDOW_DIMENSION_PX, MIN_DPI_SCALE_BPS, MIN_WINDOW_DIMENSION_PX, PointerButtonKind,
    PointerHitboxTable, admit_events_bounded_pure, clamp_window_resize_pure,
};

#[test]
fn pointer_router_rejects_non_finite_coords_and_preserves_zero_ms_skip() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let hitboxes = PointerHitboxTable::stacked_defaults(frame.legal_actions.len());
    let mut telemetry = BridgeTelemetry::default();

    assert_eq!(
        router
            .route(
                BridgeInputEvent::Pointer(BridgePointerEvent::Move {
                    x: f32::NAN,
                    y: 10.0
                }),
                &mut frame,
                &hitboxes,
                &mut telemetry,
            )
            .expect("route move"),
        None
    );
    assert_eq!(
        router
            .route(
                BridgeInputEvent::Pointer(BridgePointerEvent::Wheel {
                    delta_y: f32::INFINITY
                }),
                &mut frame,
                &hitboxes,
                &mut telemetry,
            )
            .expect("route wheel"),
        None
    );
    let click = router
        .route(
            BridgeInputEvent::Pointer(BridgePointerEvent::Click {
                x: f32::NEG_INFINITY,
                y: f32::NAN,
                button: PointerButtonKind::Primary,
            }),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("route click");
    assert_eq!(
        click,
        Some(BridgeActionIntent::PointerClick {
            x: 0.0,
            y: 0.0,
            button: PointerButtonKind::Primary,
            hit_action_index: None,
        })
    );

    let mut queue = BridgeInputQueue::with_capacity(1);
    queue.push(BridgeInputEvent::FocusAction { action_index: 1 });
    queue.push(BridgeInputEvent::InstantSkip);
    assert_eq!(queue.dropped_count(), 1);
    assert_eq!(queue.pop_front(), Some(BridgeInputEvent::InstantSkip));
}

#[test]
fn window_resize_and_event_queue_admission_stay_clamped_and_conserved() {
    let low = clamp_window_resize_pure(0, 10, 0);
    assert_eq!(low.width_px, MIN_WINDOW_DIMENSION_PX);
    assert_eq!(low.height_px, MIN_WINDOW_DIMENSION_PX);
    assert_eq!(low.dpi_scale_bps, MIN_DPI_SCALE_BPS);

    let high = clamp_window_resize_pure(u32::MAX, u32::MAX, u32::MAX);
    assert_eq!(high.width_px, MAX_WINDOW_DIMENSION_PX);
    assert_eq!(high.height_px, MAX_WINDOW_DIMENSION_PX);
    assert_eq!(high.dpi_scale_bps, MAX_DPI_SCALE_BPS);

    let adm = admit_events_bounded_pure(MAX_EVENT_QUEUE_CAPACITY - 2, 10, MAX_EVENT_QUEUE_CAPACITY);
    assert!(adm.invariants_hold());
    assert_eq!(adm.accepted, 2);
    assert_eq!(adm.dropped, 8);
    assert_eq!(adm.new_len, MAX_EVENT_QUEUE_CAPACITY);
}
