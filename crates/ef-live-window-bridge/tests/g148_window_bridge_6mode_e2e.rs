#![forbid(unsafe_code)]
//! End-to-end verification of `ef-live-window-bridge` across all 6 play modes,
//! keyboard/gamepad/pointer/touch/assist routing, `0 ms` instant skip, and non-finite guards.

use ef_interactive_duel::{DEFAULT_SESSION_SEED, InteractiveSession, PlayMode};
use ef_live_window_bridge::{
    BridgeActionIntent, BridgeFrameState, BridgeInputEvent, BridgeInputQueue, BridgeInputRouter,
    BridgeIntentQueue, BridgeMode, BridgePointerEvent, BridgeTelemetry, HUD_STATUS_NODE_ID,
    PointerButtonKind, PointerHitboxTable, action_node_id, bridge_frame_from_session,
    bridge_mode_from_play_mode, build_accesskit_hud_snapshot, build_headless_window_bridge_app,
    play_mode_from_bridge_mode, run_live_window_bridge_showcase, sync_session_to_bridge_frame,
};
use ef_playable_shell::{AssistAction, RawGamepadButton, RawKey, TouchGesture};

#[test]
fn live_window_bridge_adapts_and_ticks_all_six_modes_in_bevy_app() {
    let mut app = build_headless_window_bridge_app();
    app.update();

    for mode in PlayMode::ALL {
        let session = InteractiveSession::new(mode, DEFAULT_SESSION_SEED).expect("session");
        let bridge_mode = bridge_mode_from_play_mode(mode);
        assert_eq!(play_mode_from_bridge_mode(bridge_mode), mode);

        let initial_frame = bridge_frame_from_session(&session);
        let snap = build_accesskit_hud_snapshot(&initial_frame, 1);
        assert_eq!(snap.summary.mode_label, bridge_mode.label());
        assert_eq!(
            snap.summary.legal_action_count,
            initial_frame.legal_actions.len()
        );
        if initial_frame.legal_actions.is_empty() {
            assert_eq!(snap.summary.focus_node_id, HUD_STATUS_NODE_ID.0);
        } else {
            assert_eq!(snap.summary.focus_node_id, action_node_id(0).0);
        }

        {
            let mut frame = app.world_mut().resource_mut::<BridgeFrameState>();
            frame.flags.cutscene_active = true;
            sync_session_to_bridge_frame(&session, &mut frame);
            let count = frame.legal_actions.len();
            *app.world_mut().resource_mut::<PointerHitboxTable>() =
                PointerHitboxTable::stacked_defaults(count);
        }
        {
            let mut queue = app.world_mut().resource_mut::<BridgeInputQueue>();
            queue.push(BridgeInputEvent::Keyboard(RawKey::ArrowDown));
            queue.push(BridgeInputEvent::Gamepad(RawGamepadButton::West));
            queue.push(BridgeInputEvent::Keyboard(RawKey::KeyC));
            queue.push(BridgeInputEvent::Assist(AssistAction::HighContrastCycle));
        }
        app.update();

        let frame = app.world().resource::<BridgeFrameState>();
        assert_eq!(frame.mode, bridge_mode);
        assert!(!frame.flags.cutscene_active);
        assert_eq!(frame.last_skip_latency_ms, Some(0));
    }

    let telemetry = app.world().resource::<BridgeTelemetry>();
    assert_eq!(telemetry.skip_latency_violations, 0);
    assert_eq!(telemetry.max_skip_latency_ms, 0);
    assert!(telemetry.instant_skip_count >= 6);

    let intents = app.world().resource::<BridgeIntentQueue>();
    assert!(!intents.is_empty());

    let report = run_live_window_bridge_showcase();
    assert!(report.all_checks_passed);
    assert_eq!(report.max_skip_latency_ms, 0);
    assert!(report.keyboard_parity_ok);
    assert!(report.instant_skip_guarantee_ok);
    assert_eq!(report.active_mode, BridgeMode::Commander);
}

#[test]
fn input_router_guards_empty_actions_non_finite_pointers_and_zero_ms_skip() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let mut telemetry = BridgeTelemetry::default();
    frame.legal_actions.clear();
    let hitboxes = PointerHitboxTable::stacked_defaults(0);

    // Focus navigation and explicit focus selection on empty action lists must clamp safely.
    assert_eq!(
        router
            .route(
                BridgeInputEvent::FocusAction {
                    action_index: usize::MAX,
                },
                &mut frame,
                &hitboxes,
                &mut telemetry,
            )
            .expect("empty focus"),
        None
    );
    assert_eq!(frame.focused_action_index, 0);
    assert!(matches!(
        router
            .route(
                BridgeInputEvent::Keyboard(RawKey::ArrowUp),
                &mut frame,
                &hitboxes,
                &mut telemetry,
            )
            .expect("arrow up empty"),
        Some(BridgeActionIntent::MoveFocus {
            new_focus_index: 0,
            ..
        })
    ));

    // Non-finite pointer move/wheel produce no intent; non-finite click sanitizes to (0, 0).
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            router
                .route(
                    BridgeInputEvent::Pointer(BridgePointerEvent::Move { x: bad, y: 10.0 }),
                    &mut frame,
                    &hitboxes,
                    &mut telemetry,
                )
                .expect("nan hover"),
            None
        );
        assert_eq!(
            router
                .route(
                    BridgeInputEvent::Pointer(BridgePointerEvent::Wheel { delta_y: bad }),
                    &mut frame,
                    &hitboxes,
                    &mut telemetry,
                )
                .expect("nan wheel"),
            None
        );
        let click = router
            .route(
                BridgeInputEvent::Pointer(BridgePointerEvent::Click {
                    x: bad,
                    y: bad,
                    button: PointerButtonKind::Primary,
                }),
                &mut frame,
                &hitboxes,
                &mut telemetry,
            )
            .expect("nan click");
        assert!(matches!(
            click,
            Some(BridgeActionIntent::PointerClick {
                x,
                y,
                hit_action_index: None,
                ..
            }) if x == 0.0 && y == 0.0
        ));
    }

    // Touch double-tap skip and explicit InstantSkip both enforce 0 ms latency.
    frame.flags.cutscene_active = true;
    assert_eq!(
        router
            .route(
                BridgeInputEvent::Touch(TouchGesture::DoubleTapSkip),
                &mut frame,
                &hitboxes,
                &mut telemetry,
            )
            .expect("double tap skip"),
        Some(BridgeActionIntent::InstantSkip { latency_ms: 0 })
    );
    assert!(!frame.flags.cutscene_active);

    frame.flags.cutscene_active = true;
    assert_eq!(
        router
            .route(
                BridgeInputEvent::InstantSkip,
                &mut frame,
                &hitboxes,
                &mut telemetry,
            )
            .expect("explicit skip"),
        Some(BridgeActionIntent::InstantSkip { latency_ms: 0 })
    );
    assert_eq!(telemetry.skip_latency_violations, 0);
    assert_eq!(telemetry.max_skip_latency_ms, 0);
}
