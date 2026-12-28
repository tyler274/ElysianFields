//! G140 audit regression tests for `ef-live-window-bridge`.
//!
//! Covers bounded input/intent queues, `0 ms` instant-skip starvation
//! protection, non-finite pointer rejection, hitbox validity checks, safe
//! focus wraparound from tampered indices, `NaN` clarity recovery, and
//! pure-ASCII / spoiler-safe surface copy.

#![forbid(unsafe_code)]

use ef_bevy_table_3d::ClarityTransitionState;
use ef_interactive_duel::{DEFAULT_SESSION_SEED, InteractiveSession, PlayMode};
use ef_live_window_bridge::{
    BridgeActionIntent, BridgeFrameState, BridgeInputEvent, BridgeInputQueue, BridgeInputRouter,
    BridgeIntentQueue, BridgeMode, BridgePointerEvent, BridgeTelemetry, MAX_EVENT_QUEUE_CAPACITY,
    PointerActionHitbox, PointerButtonKind, PointerHitboxTable, WcagContrastProfileSpec,
    bridge_frame_from_session, build_headless_window_bridge_app, target_platform_matrix,
};
use ef_playable_shell::{ColorVisionPreference, RawKey};

fn gated_token() -> String {
    const ENC: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    ENC.iter().map(|b| char::from(b ^ 0x5a)).collect::<String>()
}

fn assert_clean_text(label: &str, text: &str, forbidden: &str) {
    assert!(text.is_ascii(), "non-ASCII text in {label}: {text:?}");
    assert!(
        !text.to_ascii_lowercase().contains(forbidden),
        "gated spoiler token found in {label}"
    );
}

#[test]
fn input_queue_is_bounded_and_preserves_instant_skip() {
    let mut q = BridgeInputQueue::with_capacity(4);
    assert_eq!(q.capacity(), 4);
    for _ in 0..10 {
        q.push(BridgeInputEvent::Keyboard(RawKey::ArrowDown));
    }
    assert_eq!(q.len(), 4);
    assert_eq!(q.dropped_count(), 6);

    // InstantSkip must never be dropped even when the queue is saturated.
    q.push(BridgeInputEvent::InstantSkip);
    assert_eq!(q.len(), 4);
    assert_eq!(q.dropped_count(), 7);

    let mut seen_skip = false;
    while let Some(ev) = q.pop_front() {
        if ev == BridgeInputEvent::InstantSkip {
            seen_skip = true;
        }
    }
    assert!(seen_skip);

    // Excessive capacity requests clamp down to MAX_EVENT_QUEUE_CAPACITY.
    let huge_in = BridgeInputQueue::with_capacity(usize::MAX);
    assert_eq!(huge_in.capacity(), MAX_EVENT_QUEUE_CAPACITY);

    let huge_out = BridgeIntentQueue::new(usize::MAX);
    assert_eq!(huge_out.max_retained(), MAX_EVENT_QUEUE_CAPACITY);
}

#[test]
fn non_finite_pointer_events_and_invalid_hitboxes_fail_closed() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let mut telemetry = BridgeTelemetry::default();
    let hitboxes = PointerHitboxTable {
        hitboxes: vec![
            PointerActionHitbox {
                action_index: 0,
                min_x: f32::NAN,
                min_y: 0.0,
                max_x: 100.0,
                max_y: 100.0,
            },
            PointerActionHitbox {
                action_index: 1,
                min_x: 200.0,
                min_y: 0.0,
                max_x: 100.0,
                max_y: 100.0,
            },
        ],
    };
    assert_eq!(hitboxes.hit_test(50.0, 50.0), None);
    assert_eq!(hitboxes.hit_test(150.0, 50.0), None);

    for ev in [
        BridgePointerEvent::Move {
            x: f32::NAN,
            y: 10.0,
        },
        BridgePointerEvent::Move {
            x: 10.0,
            y: f32::INFINITY,
        },
        BridgePointerEvent::Wheel { delta_y: f32::NAN },
        BridgePointerEvent::Wheel {
            delta_y: f32::INFINITY,
        },
    ] {
        let intent = router
            .route(
                BridgeInputEvent::Pointer(ev),
                &mut frame,
                &hitboxes,
                &mut telemetry,
            )
            .expect("route non-finite pointer");
        assert!(intent.is_none(), "expected drop for {ev:?}");
    }

    // Non-finite click misses every hitbox and emits sanitized finite coordinates.
    let click_intent = router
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
        .expect("route non-finite click");
    assert!(matches!(
        click_intent,
        Some(BridgeActionIntent::PointerClick {
            x,
            y,
            hit_action_index: None,
            ..
        }) if x.is_finite() && y.is_finite()
    ));
    assert_eq!(telemetry.pointer_clicks, 1);
}

#[test]
fn navigation_handles_tampered_focus_index_without_overflow() {
    let mut router = BridgeInputRouter::default();
    let mut frame = BridgeFrameState::default();
    let hitboxes = PointerHitboxTable::default();
    let mut telemetry = BridgeTelemetry::default();
    frame.focused_action_index = usize::MAX;

    let _ = router
        .route(
            BridgeInputEvent::Keyboard(RawKey::ArrowDown),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("down nav");
    assert!(frame.focused_action_index < frame.legal_actions.len());
    assert_eq!(frame.focused_action_index, 0);

    frame.focused_action_index = usize::MAX;
    let _ = router
        .route(
            BridgeInputEvent::Keyboard(RawKey::ArrowUp),
            &mut frame,
            &hitboxes,
            &mut telemetry,
        )
        .expect("up nav");
    assert_eq!(frame.focused_action_index, frame.legal_actions.len() - 2);
}

#[test]
fn nan_clarity_progress_recovers_in_plugin_tick() {
    let mut app = build_headless_window_bridge_app();
    app.world_mut()
        .resource_mut::<ClarityTransitionState>()
        .progress = f32::NAN;
    app.update();
    let progress = app.world().resource::<ClarityTransitionState>().progress;
    assert!(progress.is_finite());
    assert!(progress > 0.0);
}

#[test]
fn surface_labels_and_adapted_session_frames_are_ascii_and_spoiler_safe() {
    let forbidden = gated_token();
    for mode in BridgeMode::ALL {
        assert_clean_text("mode.label", mode.label(), &forbidden);
        assert_clean_text("mode.slug", mode.slug(), &forbidden);
    }
    for entry in target_platform_matrix() {
        assert_clean_text("platform.label", entry.platform.label(), &forbidden);
        assert_clean_text("platform.triple", &entry.target_triple, &forbidden);
        assert_clean_text("platform.notes", &entry.notes, &forbidden);
        assert_clean_text("platform.a11y", &entry.accesskit_bridge, &forbidden);
    }
    for pref in [
        ColorVisionPreference::Standard,
        ColorVisionPreference::Protanopia,
        ColorVisionPreference::Deuteranopia,
        ColorVisionPreference::Tritanopia,
        ColorVisionPreference::HighContrast,
    ] {
        let spec = WcagContrastProfileSpec::from_preference(pref);
        assert_clean_text("wcag.label", &spec.label, &forbidden);
        assert_clean_text("wcag.level", &spec.wcag_level, &forbidden);
    }
    for mode in PlayMode::ALL {
        let session = InteractiveSession::new(mode, DEFAULT_SESSION_SEED).expect("session");
        let frame = bridge_frame_from_session(&session);
        assert_clean_text("frame.status", &frame.status_message, &forbidden);
        assert_clean_text("frame.phase", &frame.phase_label, &forbidden);
        for action in &frame.legal_actions {
            assert_clean_text("action.label", &action.label, &forbidden);
            if let Some(detail) = &action.detail {
                assert_clean_text("action.detail", detail, &forbidden);
            }
        }
    }
}
