#![forbid(unsafe_code)]

use ef_live_client_loop::{
    ActiveSessionKind, ClientError, ClientEvent, ClientLoopBoundsError, ClientScreen,
    ClientSessionState, FixedTimestepState, InputQueueRingState, MAX_ACCUMULATOR_TICKS,
    MAX_INPUT_QUEUE_CAP, MAX_STEPS_PER_FRAME, MIN_INPUT_QUEUE_CAP, advance_tick_sequence,
    check_tick_sequence_monotonic, clamp_input_queue_cap, run_live_client_loop_showcase,
    step_fixed_timestep_pure,
};

#[test]
fn fixed_timestep_clamps_spikes_guards_overflow_and_enforces_monotonic_ticks() {
    let outcome = step_fixed_timestep_pure(0, u64::MAX, 16, 0).expect("clamped spike");
    assert!(outcome.steps_executed <= MAX_STEPS_PER_FRAME);
    assert!(outcome.accumulator_ticks <= MAX_ACCUMULATOR_TICKS);
    assert!(outcome.dropped_delta_ticks > 0);
    assert_eq!(outcome.tick_sequence, u64::from(outcome.steps_executed));

    // Near-u64::MAX sequence fails closed on overflow rather than wrapping.
    assert_eq!(
        advance_tick_sequence(u64::MAX, 1),
        Err(ClientLoopBoundsError::TickSequenceExhausted {
            current: u64::MAX,
            delta: 1,
        })
    );
    assert_eq!(
        check_tick_sequence_monotonic(10, 9),
        Err(ClientLoopBoundsError::TickSequenceRegression {
            previous: 10,
            next: 9,
        })
    );

    let mut ts = FixedTimestepState::new(16);
    let step1 = ts.advance_frame(32).expect("2 steps");
    assert_eq!(step1.steps_executed, 2);
    assert_eq!(ts.tick_sequence, 2);
    let partial = ts.advance_frame(5).expect("partial accumulate");
    assert_eq!(partial.steps_executed, 0);
    assert_eq!(ts.accumulator_ticks, 5);
    ts.clear_accumulator();
    assert_eq!(ts.accumulator_ticks, 0);
    assert_eq!(ts.tick_sequence, 2);
}

#[test]
fn input_queue_ring_enforces_bounds_wraparound_and_overwrite_accounting() {
    assert_eq!(clamp_input_queue_cap(0), MIN_INPUT_QUEUE_CAP);
    assert_eq!(clamp_input_queue_cap(usize::MAX), MAX_INPUT_QUEUE_CAP);
    assert!(InputQueueRingState::new(0).is_err());
    assert!(InputQueueRingState::new(MAX_INPUT_QUEUE_CAP + 1).is_err());

    let mut ring = InputQueueRingState::new(3).expect("valid cap 3");
    assert_eq!(
        ring.pop_front(),
        Err(ClientLoopBoundsError::InputQueueEmpty)
    );
    assert_eq!(ring.push_back(), Ok(0));
    assert_eq!(ring.push_back(), Ok(1));
    assert_eq!(ring.push_back(), Ok(2));
    assert!(ring.is_full());
    assert_eq!(
        ring.push_back(),
        Err(ClientLoopBoundsError::InputQueueFull {
            len: 3,
            capacity: 3
        })
    );

    // Overwrite drops oldest and advances head modulo capacity.
    assert_eq!(ring.push_overwrite_oldest(), 0);
    assert_eq!(ring.head(), 1);
    assert_eq!(ring.len(), 3);
    assert_eq!(ring.dropped_events(), 1);
    assert_eq!(ring.pop_front(), Ok(1));
    assert_eq!(ring.pop_front(), Ok(2));
    assert_eq!(ring.pop_front(), Ok(0));
    assert!(ring.is_empty());

    ring.clear();
    assert_eq!(ring.dropped_events(), 1);
}

#[test]
fn session_pause_resume_disconnect_reconnect_lifecycle_and_digest_parity() {
    let mut state = ClientSessionState::new(2026);
    let initial_digest = state.digest();
    assert_ne!(initial_digest, 0);

    // Pause before starting any session or while already paused fails closed.
    state
        .apply(ClientEvent::StartSession {
            kind: ActiveSessionKind::CommanderLobby,
            target_screen: ClientScreen::CommanderLobby,
        })
        .expect("start commander lobby");
    state.apply(ClientEvent::Pause).expect("pause");
    assert!(state.is_paused());
    assert_eq!(
        state.apply(ClientEvent::Pause),
        Err(ClientError::AlreadyPaused)
    );
    state
        .apply(ClientEvent::ResumeSession)
        .expect("resume session clears pause");
    assert!(!state.is_paused());
    assert_eq!(state.current_screen(), ClientScreen::CommanderLobby);

    // Disconnect freezes stepping and rejects duplicate disconnect; reconnect restores cleanly.
    state
        .apply(ClientEvent::Disconnect {
            reason: "peer_timeout".to_owned(),
        })
        .expect("disconnect");
    assert!(state.is_disconnected());
    let frozen_digest = state.digest();
    assert_eq!(
        state.apply(ClientEvent::Disconnect {
            reason: "again".to_owned(),
        }),
        Err(ClientError::AlreadyDisconnected)
    );
    assert_eq!(state.digest(), frozen_digest);

    state.apply(ClientEvent::Reconnect).expect("reconnect");
    assert!(!state.is_disconnected());
    assert_eq!(state.disconnect_reason(), None);
    assert_ne!(state.digest(), initial_digest);
}

#[test]
fn live_client_loop_showcase_is_deterministic_across_repeated_runs() {
    let a = run_live_client_loop_showcase();
    let b = run_live_client_loop_showcase();
    assert_eq!(a, b);
    assert_eq!(a.final_digest, b.final_digest);
    assert_ne!(a.final_digest, 0);
}
