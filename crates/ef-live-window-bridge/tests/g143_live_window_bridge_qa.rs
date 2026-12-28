#![forbid(unsafe_code)]

use ef_live_window_bridge::{
    BridgeActionIntent, BridgeFrameState, BridgeInputEvent, BridgeInputRouter, BridgeMode,
    BridgePointerEvent, BridgeTelemetry, HUD_LIST_NODE_ID, HUD_ROOT_NODE_ID, HUD_SKIP_NODE_ID,
    HUD_STATUS_NODE_ID, HUD_WCAG_NODE_ID, MAX_DPI_SCALE_BPS, MAX_WINDOW_DIMENSION_PX,
    MIN_DPI_SCALE_BPS, MIN_WINDOW_DIMENSION_PX, PointerActionHitbox, PointerButtonKind,
    PointerHitboxTable, action_node_id, build_accesskit_hud_snapshot, clamp_dpi_scale_bps_pure,
    clamp_window_resize_pure, run_live_window_bridge_showcase, scaled_pixel_dimension_pure,
    validate_window_resize,
};
use ef_playable_shell::{AssistAction, RawGamepadButton, RawKey, TouchGesture};

#[test]
fn accesskit_hud_snapshot_contains_required_landmarks_and_tracks_focus() {
    let frame = BridgeFrameState {
        focused_action_index: 1,
        ..BridgeFrameState::default()
    };
    let snap = build_accesskit_hud_snapshot(&frame, 7);

    assert!(snap.find_node(HUD_ROOT_NODE_ID).is_some());
    assert!(snap.find_node(HUD_STATUS_NODE_ID).is_some());
    assert!(snap.find_node(HUD_WCAG_NODE_ID).is_some());
    assert!(snap.find_node(HUD_SKIP_NODE_ID).is_some());
    assert!(snap.find_node(HUD_LIST_NODE_ID).is_some());
    for idx in 0..frame.legal_actions.len() {
        assert!(snap.find_node(action_node_id(idx)).is_some());
    }
    assert_eq!(snap.tree_update.focus, action_node_id(1));
    assert_eq!(snap.node_summaries.len(), snap.tree_update.nodes.len());
    assert_eq!(snap.summary.revision, 7);

    // Repeating with identical frame and revision yields identical summary.
    let snap_repeat = build_accesskit_hud_snapshot(&frame, 7);
    assert_eq!(snap.summary, snap_repeat.summary);
    assert_eq!(snap.node_summaries, snap_repeat.node_summaries);
}

#[test]
fn zero_ms_instant_skip_and_mode_switch_hold_across_all_input_devices() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let hitboxes = PointerHitboxTable::default();
    let mut telemetry = BridgeTelemetry::default();

    // Verify 0 ms instant skip across keyboard/explicit, gamepad West, and touch double-tap.
    for (idx, event) in [
        BridgeInputEvent::InstantSkip,
        BridgeInputEvent::Gamepad(RawGamepadButton::West),
        BridgeInputEvent::Touch(TouchGesture::DoubleTapSkip),
    ]
    .into_iter()
    .enumerate()
    {
        frame.flags.cutscene_active = true;
        let intent = router
            .route(event, &mut frame, &hitboxes, &mut telemetry)
            .expect("skip route succeeds");
        assert_eq!(
            intent,
            Some(BridgeActionIntent::InstantSkip { latency_ms: 0 })
        );
        assert!(!frame.flags.cutscene_active);
        assert_eq!(frame.last_skip_latency_ms, Some(0));
        assert_eq!(telemetry.instant_skip_count, (idx + 1) as u64);
    }

    // Mode switching via Digit1..Digit4 covers distinct BridgeMode variants cleanly.
    let mut seen_modes = Vec::new();
    for key in [
        RawKey::Digit1,
        RawKey::Digit2,
        RawKey::Digit3,
        RawKey::Digit4,
    ] {
        let intent = router
            .route(
                BridgeInputEvent::Keyboard(key),
                &mut frame,
                &hitboxes,
                &mut telemetry,
            )
            .expect("mode switch succeeds");
        assert!(matches!(
            intent,
            Some(BridgeActionIntent::RequestModeSwitch { .. })
        ));
        seen_modes.push(frame.mode);
    }
    assert!(seen_modes.contains(&BridgeMode::Commander));
    assert!(seen_modes.iter().all(|m| !m.label().is_empty()));

    // Assistive WCAG cycle advances color-vision profile and updates telemetry.
    let before_pref = frame.color_vision;
    let assist_intent = router
        .route(
            BridgeInputEvent::Assist(AssistAction::HighContrastCycle),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("assist cycle succeeds");
    assert!(matches!(
        assist_intent,
        Some(BridgeActionIntent::CycleColorVision { .. })
    ));
    assert_ne!(frame.color_vision, before_pref);
    assert_eq!(telemetry.color_vision_cycles, 1);
}

#[test]
fn pointer_hit_focus_disabled_action_and_window_resize_bounds_hold() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let mut telemetry = BridgeTelemetry::default();
    let hitboxes = PointerHitboxTable {
        hitboxes: vec![
            PointerActionHitbox {
                action_index: 0,
                min_x: 10.0,
                min_y: 10.0,
                max_x: 100.0,
                max_y: 50.0,
            },
            PointerActionHitbox {
                action_index: 99, // out of bounds for frame.legal_actions
                min_x: 110.0,
                min_y: 10.0,
                max_x: 200.0,
                max_y: 50.0,
            },
        ],
    };

    // Out-of-range hitbox focus must not panic or corrupt focused_action_index.
    frame.focused_action_index = 0;
    let _ = router
        .route(
            BridgeInputEvent::Pointer(BridgePointerEvent::Move { x: 150.0, y: 25.0 }),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("move route");
    assert_eq!(frame.focused_action_index, 0);

    // Clicking a disabled action emits PointerClick rather than SelectAction.
    frame.legal_actions[0].enabled = false;
    let click = router
        .route(
            BridgeInputEvent::Pointer(BridgePointerEvent::Click {
                x: 50.0,
                y: 25.0,
                button: PointerButtonKind::Primary,
            }),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("disabled click route");
    assert!(matches!(
        click,
        Some(BridgeActionIntent::PointerClick {
            hit_action_index: Some(0),
            ..
        })
    ));

    // Window resize & DPI scaling clamp deterministically and validate bounds.
    let clamped = clamp_window_resize_pure(0, u32::MAX, u32::MAX);
    assert_eq!(clamped.width_px, MIN_WINDOW_DIMENSION_PX);
    assert_eq!(clamped.height_px, MAX_WINDOW_DIMENSION_PX);
    assert_eq!(clamped.dpi_scale_bps, MAX_DPI_SCALE_BPS);
    assert!(clamped.invariants_hold());
    assert!(validate_window_resize(0, 720, 10_000).is_err());
    assert_eq!(clamp_dpi_scale_bps_pure(0), MIN_DPI_SCALE_BPS);
    assert!(scaled_pixel_dimension_pure(MAX_WINDOW_DIMENSION_PX, MAX_DPI_SCALE_BPS) > 0);
}

#[test]
fn live_window_bridge_showcase_is_deterministic_and_zero_latency() {
    let a = run_live_window_bridge_showcase();
    let b = run_live_window_bridge_showcase();
    assert_eq!(a, b);
    assert_eq!(a.report_digest, b.report_digest);
    assert!(a.all_checks_passed);
    assert_eq!(a.max_skip_latency_ms, 0);
    assert!(a.instant_skip_guarantee_ok);
    assert!(a.keyboard_parity_ok);
    assert!(a.tabletop_plugin_mounted);
    assert!(a.renderer_plugin_mounted);
    assert!(a.renderer_zero_capacity_growth);
}
