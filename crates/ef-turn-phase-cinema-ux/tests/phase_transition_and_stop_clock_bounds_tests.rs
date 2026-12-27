//! Integration tests for 12-step MTG CR 500 turn FSM transitions, LIFO extra-turn
//! stack cap, skip-phase flags, and reduced-motion zero-delay transition clock.

use ef_turn_phase_cinema_ux::{
    MAX_EXTRA_TURN_QUEUE, MAX_STANDARD_TRANSITION_MS, MTG_TURN_STEP_COUNT, MtgTurnStep12,
    PhaseRailStep, REDUCED_MOTION_TRANSITION_MS, SkipPhaseFlags, TurnTransitionClockError,
    advance_turn_step_pure, effective_transition_duration_ms_pure, enqueue_extra_turn_pure,
    new_turn_fsm_state, turn_transition_digest,
};

#[test]
fn twelve_step_fsm_cycles_cleanly_and_projects_onto_phase_rail() {
    assert_eq!(MtgTurnStep12::ALL.len(), MTG_TURN_STEP_COUNT);
    assert!(!MtgTurnStep12::Untap.gives_priority_by_default());
    assert!(!MtgTurnStep12::Cleanup.gives_priority_by_default());
    assert!(MtgTurnStep12::Main1.gives_priority_by_default());
    assert!(MtgTurnStep12::EndOfCombat.is_combat());
    assert_eq!(
        MtgTurnStep12::EndOfCombat.to_phase_rail_step(),
        PhaseRailStep::CombatDamage
    );

    let mut state = new_turn_fsm_state(4, 0).expect("valid 4-player pod");
    for idx in 0..MTG_TURN_STEP_COUNT {
        assert_eq!(state.step, MtgTurnStep12::ALL[idx]);
        assert_eq!(MtgTurnStep12::from_index(idx), Some(state.step));
        let (next, spec) = advance_turn_step_pure(state, SkipPhaseFlags::NONE, 450, false);
        assert_eq!(spec.animation_duration_ms, 450);
        if idx == MTG_TURN_STEP_COUNT - 1 {
            assert!(spec.wrapped_to_new_turn);
            assert!(!spec.took_extra_turn);
            assert_eq!(next.turn_number, 2);
            assert_eq!(next.active_seat, 1);
        } else {
            assert!(!spec.wrapped_to_new_turn);
            assert_eq!(next.turn_number, 1);
        }
        state = next;
    }

    // Invalid pod / seat rejected fail-closed.
    assert_eq!(
        new_turn_fsm_state(0, 0),
        Err(TurnTransitionClockError::InvalidSeatCount { seat_count: 0 })
    );
    assert_eq!(
        new_turn_fsm_state(4, 4),
        Err(TurnTransitionClockError::InvalidSeat {
            seat: 4,
            seat_count: 4,
        })
    );
}

#[test]
fn skip_flags_extra_turns_lifo_and_reduced_motion_clock() {
    assert_eq!(
        effective_transition_duration_ms_pure(99_999, true),
        REDUCED_MOTION_TRANSITION_MS
    );
    assert_eq!(
        effective_transition_duration_ms_pure(99_999, false),
        MAX_STANDARD_TRANSITION_MS
    );

    let mut state = new_turn_fsm_state(4, 0).expect("valid state");
    state.step = MtgTurnStep12::Main1;
    let skip_combat = SkipPhaseFlags {
        mask: SkipPhaseFlags::SKIP_COMBAT,
    };
    let (after_skip, skip_spec) = advance_turn_step_pure(state, skip_combat, 500, true);
    assert_eq!(after_skip.step, MtgTurnStep12::Main2);
    assert_eq!(skip_spec.skipped_count, 5);
    assert_eq!(skip_spec.animation_duration_ms, 0);

    // Cleanup can never be skipped even when every bit is set.
    let all_skipped = SkipPhaseFlags { mask: u16::MAX };
    assert!(!all_skipped.is_skipped(MtgTurnStep12::Cleanup));
    let (landed_cleanup, _) = advance_turn_step_pure(after_skip, all_skipped, 300, true);
    assert_eq!(landed_cleanup.step, MtgTurnStep12::Cleanup);

    // Extra turns resolve strictly LIFO (CR 500.7) and fail closed past MAX_EXTRA_TURN_QUEUE.
    let mut queued = landed_cleanup;
    queued = enqueue_extra_turn_pure(queued, 2).expect("enqueue seat 2");
    queued = enqueue_extra_turn_pure(queued, 3).expect("enqueue seat 3");
    let (turn_a, spec_a) = advance_turn_step_pure(queued, SkipPhaseFlags::NONE, 250, true);
    assert!(spec_a.took_extra_turn);
    assert_eq!(turn_a.active_seat, 3);
    assert_eq!(turn_a.extra_turn_len, 1);

    // Advance straight through to next turn -> pops seat 2.
    let (turn_b, spec_b) = advance_turn_step_pure(turn_a, all_skipped, 250, true);
    assert_eq!(turn_b.step, MtgTurnStep12::Cleanup);
    let (turn_c, spec_c) = advance_turn_step_pure(turn_b, SkipPhaseFlags::NONE, 250, false);
    assert!(spec_c.took_extra_turn);
    assert_eq!(turn_c.active_seat, 2);
    assert_eq!(turn_c.extra_turn_len, 0);
    assert_ne!(
        turn_transition_digest(&turn_a, &spec_a),
        turn_transition_digest(&turn_c, &spec_c)
    );
    assert_ne!(spec_b.animation_duration_ms, spec_c.animation_duration_ms);

    // Fill queue to cap, verify next push fails closed.
    let mut fill = turn_c;
    for i in 0..MAX_EXTRA_TURN_QUEUE {
        fill = enqueue_extra_turn_pure(fill, (i % 4) as u8).expect("within cap");
    }
    assert_eq!(
        enqueue_extra_turn_pure(fill, 0),
        Err(TurnTransitionClockError::ExtraTurnQueueFull {
            cap: MAX_EXTRA_TURN_QUEUE,
        })
    );
}
