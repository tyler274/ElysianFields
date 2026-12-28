//! Live Window Bridge Input Routing & Viewport Bounds QA (G140.56).
//!
//! Verifies:
//! - Cross-device input routing (`Keyboard`, `Pointer`, `FocusAction`, `InstantSkip`)
//!   including focus wraparound, hitbox containment, `NaN` pointer safety, and the
//!   strict `0ms` instant tactical skip contract.
//! - Event-queue capacity clamping, fail-closed validation, and exact
//!   `accepted + dropped == requested` conservation across burst/overflow inputs.
//! - Logical viewport resize bounds, half-up DPI basis-point scaling, exact `u64`
//!   pixel count, and typed fail-closed validation errors.
//! - AccessKit HUD snapshot construction, 4-target platform matrix coverage, and
//!   headless Bevy `0.20.1` bridge app ticking.

use ef_live_window_bridge::{
    BridgeActionIntent, BridgeFrameState, BridgeInputEvent, BridgeInputRouter, BridgePointerEvent,
    BridgeTelemetry, DEFAULT_DPI_SCALE_BPS, DEFAULT_EVENT_QUEUE_CAPACITY, MAX_DPI_SCALE_BPS,
    MAX_EVENT_QUEUE_CAPACITY, MAX_WINDOW_DIMENSION_PX, MIN_DPI_SCALE_BPS, MIN_EVENT_QUEUE_CAPACITY,
    MIN_WINDOW_DIMENSION_PX, PointerButtonKind, PointerHitboxTable, WindowBridgeBoundsError,
    WindowResizeBounds, admit_events_bounded_pure, build_accesskit_hud_snapshot,
    build_headless_window_bridge_app, clamp_dpi_scale_bps_pure, clamp_event_queue_capacity_pure,
    clamp_window_dimension_pure, clamp_window_resize_pure, scaled_pixel_dimension_pure,
    target_platform_matrix, validate_event_queue_capacity, validate_window_resize,
};
use ef_playable_shell::RawKey;

#[test]
fn input_routing_cross_device_focus_wrap_pointer_hitbox_and_zero_ms_skip() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let hitboxes = PointerHitboxTable::stacked_defaults(frame.legal_actions.len());
    let mut telemetry = BridgeTelemetry::default();
    assert!(frame.legal_actions.len() >= 3);

    // ArrowUp from index 0 wraps to last legal action; ArrowDown wraps back to 0.
    let up = router
        .route(
            BridgeInputEvent::Keyboard(RawKey::ArrowUp),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("ArrowUp routes cleanly");
    assert_eq!(frame.focused_action_index, frame.legal_actions.len() - 1);
    assert!(matches!(up, Some(BridgeActionIntent::MoveFocus { .. })));

    let down = router
        .route(
            BridgeInputEvent::Keyboard(RawKey::ArrowDown),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("ArrowDown routes cleanly");
    assert_eq!(frame.focused_action_index, 0);
    assert!(matches!(down, Some(BridgeActionIntent::MoveFocus { .. })));

    // FocusAction clamps out-of-range index to last valid action.
    let clamped_focus = router
        .route(
            BridgeInputEvent::FocusAction { action_index: 999 },
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("FocusAction routes cleanly");
    assert_eq!(
        clamped_focus,
        Some(BridgeActionIntent::SetFocus {
            action_index: frame.legal_actions.len() - 1,
        })
    );

    // Pointer hover & primary click inside first hitbox select action 0.
    let rect0 = hitboxes.hitboxes[0];
    let cx = (rect0.min_x + rect0.max_x) * 0.5;
    let cy = (rect0.min_y + rect0.max_y) * 0.5;
    let _hover = router
        .route(
            BridgeInputEvent::Pointer(BridgePointerEvent::Move { x: cx, y: cy }),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("hover routes");
    assert_eq!(frame.focused_action_index, 0);

    let click = router
        .route(
            BridgeInputEvent::Pointer(BridgePointerEvent::Click {
                x: cx,
                y: cy,
                button: PointerButtonKind::Primary,
            }),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("click routes");
    assert!(matches!(
        click,
        Some(BridgeActionIntent::SelectAction {
            action_index: 0,
            ..
        })
    ));

    // Non-finite NaN pointer coordinates miss every hitbox safely.
    let nan_click = router
        .route(
            BridgeInputEvent::Pointer(BridgePointerEvent::Click {
                x: f32::NAN,
                y: f32::INFINITY,
                button: PointerButtonKind::Primary,
            }),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("NaN click routes safely");
    assert!(matches!(
        nan_click,
        Some(BridgeActionIntent::PointerClick {
            hit_action_index: None,
            ..
        })
    ));

    // Wheel maps cleanly to CameraScroll.
    let wheel = router
        .route(
            BridgeInputEvent::Pointer(BridgePointerEvent::Wheel { delta_y: -3.0 }),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("wheel routes");
    assert!(matches!(
        wheel,
        Some(BridgeActionIntent::CameraScroll { .. })
    ));

    // InstantSkip guarantees strict 0ms latency and zero violations.
    frame.flags.cutscene_active = true;
    let skip = router
        .route(
            BridgeInputEvent::InstantSkip,
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("instant skip routes");
    assert_eq!(
        skip,
        Some(BridgeActionIntent::InstantSkip { latency_ms: 0 })
    );
    assert_eq!(frame.last_skip_latency_ms, Some(0));
    assert_eq!(telemetry.skip_latency_violations, 0);
}

#[test]
fn event_queue_capacity_admission_and_overflow_conservation() {
    let raw_caps = [
        0_usize,
        MIN_EVENT_QUEUE_CAPACITY,
        DEFAULT_EVENT_QUEUE_CAPACITY,
        MAX_EVENT_QUEUE_CAPACITY,
        usize::MAX,
    ];
    let mut prev = 0_usize;
    for raw in raw_caps {
        let clamped = clamp_event_queue_capacity_pure(raw);
        assert!((MIN_EVENT_QUEUE_CAPACITY..=MAX_EVENT_QUEUE_CAPACITY).contains(&clamped));
        assert!(clamped >= prev);
        prev = clamped;
    }

    assert!(validate_event_queue_capacity(0).is_err());
    assert!(validate_event_queue_capacity(MAX_EVENT_QUEUE_CAPACITY + 1).is_err());
    assert_eq!(
        validate_event_queue_capacity(DEFAULT_EVENT_QUEUE_CAPACITY),
        Ok(DEFAULT_EVENT_QUEUE_CAPACITY)
    );

    // Multi-batch admission into a bounded queue of 128 events.
    let mut len = 0_usize;
    let mut total_accepted = 0_usize;
    let mut total_dropped = 0_usize;
    let mut total_requested = 0_usize;
    for req in [40_usize, 60, 50, 20] {
        let adm = admit_events_bounded_pure(len, req, 128);
        assert!(adm.invariants_hold());
        assert_eq!(adm.accepted + adm.dropped, req);
        assert!(adm.new_len <= 128);
        len = adm.new_len;
        total_accepted += adm.accepted;
        total_dropped += adm.dropped;
        total_requested += req;
    }
    assert_eq!(len, 128);
    assert_eq!(total_accepted, 128);
    assert_eq!(total_dropped, 42);
    assert_eq!(total_accepted + total_dropped, total_requested);

    // Overflow-safe check with usize::MAX prior occupancy and request.
    let extreme = admit_events_bounded_pure(usize::MAX, usize::MAX, 0);
    assert!(extreme.invariants_hold());
    assert_eq!(extreme.accepted, 0);
    assert_eq!(extreme.dropped, usize::MAX);
}

#[test]
fn viewport_resize_dpi_scaling_and_fail_closed_validation() {
    let default_bounds = WindowResizeBounds::default();
    assert!(default_bounds.invariants_hold());
    assert_eq!(default_bounds.dpi_scale_bps, DEFAULT_DPI_SCALE_BPS);
    assert_eq!(default_bounds.logical_pixel_count_u64(), 1_280 * 720);

    // Monotonic clamping across dimensions and DPI basis points.
    assert_eq!(clamp_window_dimension_pure(0), MIN_WINDOW_DIMENSION_PX);
    assert_eq!(
        clamp_window_dimension_pure(u32::MAX),
        MAX_WINDOW_DIMENSION_PX
    );
    assert_eq!(clamp_dpi_scale_bps_pure(0), MIN_DPI_SCALE_BPS);
    assert_eq!(clamp_dpi_scale_bps_pure(u32::MAX), MAX_DPI_SCALE_BPS);

    let clamped = clamp_window_resize_pure(100, 10_000, 15_000);
    assert!(clamped.invariants_hold());
    assert_eq!(clamped.width_px, MIN_WINDOW_DIMENSION_PX);
    assert_eq!(clamped.height_px, MAX_WINDOW_DIMENSION_PX);
    assert_eq!(clamped.physical_width_px(), 480);
    assert_eq!(clamped.physical_height_px(), 11_520);

    // Half-up integer DPI rounding check.
    assert_eq!(scaled_pixel_dimension_pure(321, 15_000), 482);
    assert_eq!(scaled_pixel_dimension_pure(7_680, 40_000), 30_720);

    // Fail-closed validation errors on width, height, and DPI scale.
    assert!(matches!(
        validate_window_resize(MIN_WINDOW_DIMENSION_PX - 1, 720, 10_000),
        Err(WindowBridgeBoundsError::InvalidWindowDimension { axis: "width", .. })
    ));
    assert!(matches!(
        validate_window_resize(1_280, MAX_WINDOW_DIMENSION_PX + 1, 10_000),
        Err(WindowBridgeBoundsError::InvalidWindowDimension { axis: "height", .. })
    ));
    assert!(matches!(
        validate_window_resize(1_280, 720, MIN_DPI_SCALE_BPS - 1),
        Err(WindowBridgeBoundsError::InvalidDpiScaleBps { .. })
    ));
    assert!(validate_window_resize(1_920, 1_080, 12_500).is_ok());
}

#[test]
fn headless_bridge_app_accesskit_snapshot_and_platform_matrix() {
    let matrix = target_platform_matrix();
    assert_eq!(matrix.len(), 4);

    let frame = BridgeFrameState::default();
    let snap = build_accesskit_hud_snapshot(&frame, 1);
    assert!(snap.summary.total_nodes >= frame.legal_actions.len());
    for node in &snap.node_summaries {
        assert!(
            node.label.is_ascii(),
            "AccessKit node label must stay pure ASCII: {:?}",
            node.label
        );
    }

    let mut app = build_headless_window_bridge_app();
    app.update();
    app.update();
}
