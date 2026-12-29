//! Extended QA tests for `ef-turn-phase-cinema-ux` covering 12-step phase FSM,
//! extra-turn LIFO queue caps, reduced-motion instant skips, showcase determinism,
//! and transition digest stability.

#![forbid(unsafe_code)]

use ef_turn_phase_cinema_ux::{
    MAX_EXTRA_TURN_QUEUE, MAX_STANDARD_TRANSITION_MS, MTG_TURN_STEP_COUNT, MtgTurnStep12,
    REDUCED_MOTION_TRANSITION_MS, SkipPhaseFlags, TurnTransitionClockError, advance_turn_step_pure,
    effective_transition_duration_ms_pure, enqueue_extra_turn_pure, new_turn_fsm_state,
    showcase_turn_phase_cinema_ux, turn_transition_digest,
};

#[test]
fn twelve_step_fsm_and_skip_flags_cycle_deterministically() {
    assert_eq!(MTG_TURN_STEP_COUNT, 12);
    assert!(matches!(
        new_turn_fsm_state(0, 0),
        Err(TurnTransitionClockError::InvalidSeatCount { seat_count: 0 })
    ));
    let mut state = new_turn_fsm_state(4, 0).expect("valid 4-seat FSM");
    let skip_none = SkipPhaseFlags::default();
    let mut visited = Vec::new();
    for _ in 0..MTG_TURN_STEP_COUNT {
        visited.push(state.step);
        let (next, spec) = advance_turn_step_pure(state, skip_none, 300, false);
        assert_eq!(spec.animation_duration_ms, 300);
        state = next;
    }
    assert_eq!(visited, MtgTurnStep12::ALL);
    assert_eq!(state.step, MtgTurnStep12::Untap);
    assert_eq!(state.turn_number, 2);
    assert_eq!(state.active_seat, 1);

    let (s1, sp1) = advance_turn_step_pure(
        new_turn_fsm_state(4, 0).expect("valid"),
        skip_none,
        250,
        false,
    );
    let (s2, sp2) = advance_turn_step_pure(
        new_turn_fsm_state(4, 0).expect("valid"),
        skip_none,
        250,
        false,
    );
    assert_eq!(
        turn_transition_digest(&s1, &sp1),
        turn_transition_digest(&s2, &sp2)
    );
}

#[test]
fn extra_turn_queue_caps_and_reduced_motion_duration_enforces_zero_ms() {
    let mut state = new_turn_fsm_state(4, 0).expect("valid 4-seat FSM");
    for seat in 0..MAX_EXTRA_TURN_QUEUE {
        state = enqueue_extra_turn_pure(state, (seat % 4) as u8).expect("extra turn fits");
    }
    assert!(matches!(
        enqueue_extra_turn_pure(state, 0),
        Err(TurnTransitionClockError::ExtraTurnQueueFull { .. })
    ));

    assert_eq!(
        effective_transition_duration_ms_pure(u32::MAX, false),
        MAX_STANDARD_TRANSITION_MS
    );
    assert_eq!(
        effective_transition_duration_ms_pure(u32::MAX, true),
        REDUCED_MOTION_TRANSITION_MS
    );
}

#[test]
fn showcase_output_is_deterministic_and_pure_ascii() {
    let a = showcase_turn_phase_cinema_ux();
    let b = showcase_turn_phase_cinema_ux();
    assert_eq!(a, b);
    let json = serde_json::to_string(&a).expect("serialize showcase");
    assert!(json.is_ascii());
}
