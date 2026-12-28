#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-live-client-loop` covering spiral-of-death
//! timestep clamping, monotonic sequence guards, input queue ring bounds,
//! and screen FSM lifecycle invariants.

use ef_live_client_loop::{
    ActiveSessionKind, ClientError, ClientEvent, ClientLoopBoundsError, ClientScreen,
    ClientSessionState, InputQueueRingState, MAX_ACCUMULATOR_TICKS, MAX_INPUT_QUEUE_CAP,
    MAX_STEPS_PER_FRAME, step_fixed_timestep_pure,
};

#[test]
fn timestep_spiral_guard_and_ring_bounds_conserve_exact() {
    let outcome = step_fixed_timestep_pure(0, u64::MAX, 16, 0).expect("clamped step");
    assert_eq!(outcome.clamped_total_ticks, MAX_ACCUMULATOR_TICKS);
    assert!(outcome.steps_executed <= MAX_STEPS_PER_FRAME);
    assert_eq!(
        u64::from(outcome.steps_executed) * 16 + outcome.accumulator_ticks,
        outcome.clamped_total_ticks
    );
    assert!(outcome.dropped_delta_ticks > 0);

    assert_eq!(
        step_fixed_timestep_pure(0, 16, 16, u64::MAX),
        Err(ClientLoopBoundsError::TickSequenceExhausted {
            current: u64::MAX,
            delta: 1,
        })
    );

    assert_eq!(
        InputQueueRingState::new(0),
        Err(ClientLoopBoundsError::InvalidQueueCapacity { capacity: 0 })
    );
    assert_eq!(
        InputQueueRingState::new(MAX_INPUT_QUEUE_CAP + 1),
        Err(ClientLoopBoundsError::InvalidQueueCapacity {
            capacity: MAX_INPUT_QUEUE_CAP + 1
        })
    );
    let mut ring = InputQueueRingState::new(2).expect("ring");
    assert_eq!(ring.push_back(), Ok(0));
    assert_eq!(ring.push_back(), Ok(1));
    assert!(matches!(
        ring.push_back(),
        Err(ClientLoopBoundsError::InputQueueFull {
            len: 2,
            capacity: 2
        })
    ));
    let overwritten = ring.push_overwrite_oldest();
    assert_eq!(overwritten, 0);
    assert_eq!(ring.dropped_events(), 1);
    assert_eq!(ring.pop_front(), Ok(1));
}

#[test]
fn screen_fsm_rejects_illegal_navigation_and_sanitizes_disconnect_reason() {
    let mut state = ClientSessionState::new(42);
    assert!(matches!(
        state.apply(ClientEvent::NavigateTo {
            screen: ClientScreen::MatchTable,
        }),
        Err(ClientError::SessionRequired {
            screen: ClientScreen::MatchTable
        })
    ));
    assert!(matches!(
        state.apply(ClientEvent::StartSession {
            kind: ActiveSessionKind::Deckbuilder,
            target_screen: ClientScreen::MatchTable,
        }),
        Err(ClientError::InvalidSessionStart { .. })
    ));
    state
        .apply(ClientEvent::Disconnect {
            reason: "drop\n\x00\u{202e}bad".to_owned(),
        })
        .expect("disconnect");
    let reason = state.disconnect_reason().expect("reason");
    assert!(reason.is_ascii());
    assert!(!reason.bytes().any(|b| b < 0x20 || b == 0x7f));
    assert!(matches!(
        state.apply(ClientEvent::StepFrame { delta_ticks: 16 }),
        Err(ClientError::StepWhileDisconnected { .. })
    ));
}
