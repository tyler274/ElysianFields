//! Integration tests for bounded legal-action menu indexing, monotonic turn-counter
//! progression, and bounded replay-log append capping.

use ef_interactive_duel::{
    BoundedReplayLog, InteractiveBoundsError, InteractiveSession, MAX_INTERACTIVE_TURN_NUMBER,
    MAX_REPLAY_LOG_ENTRIES, PlayMode, ReplayEntry, advance_turn_monotonic_pure,
    bounded_replay_len_pure, clamp_legal_action_index_pure, clamp_turn_number_pure,
    select_legal_action_index_pure, validate_action_menu_selection,
};

fn make_entry(step_index: usize) -> ReplayEntry {
    ReplayEntry {
        step_index,
        action_id: format!("step_{step_index}"),
        turn_number: (step_index as u32) + 1,
        phase_label: "main".to_owned(),
        state_digest: (step_index as u64).wrapping_add(1),
    }
}

#[test]
fn action_menu_indexing_and_turn_ceiling_enforce_bounds() {
    assert_eq!(select_legal_action_index_pure(0, 0), None);
    assert_eq!(select_legal_action_index_pure(3, 3), None);
    assert_eq!(select_legal_action_index_pure(2, 3), Some(2));
    assert_eq!(clamp_legal_action_index_pure(0, 0), None);
    assert_eq!(clamp_legal_action_index_pure(10, 3), Some(2));

    let empty = Vec::new();
    assert_eq!(
        validate_action_menu_selection(&empty, 0),
        Err(InteractiveBoundsError::EmptyActionMenu)
    );

    let session = InteractiveSession::new(PlayMode::Tutorial, 123).expect("tutorial session");
    let actions = session.legal_actions();
    assert!(validate_action_menu_selection(&actions, 0).is_ok());
    assert_eq!(
        validate_action_menu_selection(&actions, actions.len()),
        Err(InteractiveBoundsError::ActionIndexOutOfBounds {
            index: actions.len(),
            count: actions.len(),
        })
    );

    assert_eq!(
        advance_turn_monotonic_pure(1, MAX_INTERACTIVE_TURN_NUMBER),
        Ok(2)
    );
    assert_eq!(
        advance_turn_monotonic_pure(MAX_INTERACTIVE_TURN_NUMBER, MAX_INTERACTIVE_TURN_NUMBER),
        Err(InteractiveBoundsError::TurnCeilingReached {
            current_turn: MAX_INTERACTIVE_TURN_NUMBER,
            max_turn: MAX_INTERACTIVE_TURN_NUMBER,
        })
    );
    assert_eq!(
        clamp_turn_number_pure(500, MAX_INTERACTIVE_TURN_NUMBER),
        MAX_INTERACTIVE_TURN_NUMBER
    );
}

#[test]
fn bounded_replay_log_evicts_oldest_and_preserves_invariants() {
    assert_eq!(
        BoundedReplayLog::new(0),
        Err(InteractiveBoundsError::ZeroReplayCap)
    );
    assert_eq!(
        BoundedReplayLog::new(MAX_REPLAY_LOG_ENTRIES + 1),
        Err(InteractiveBoundsError::ReplayCapTooLarge {
            cap: MAX_REPLAY_LOG_ENTRIES + 1,
            max: MAX_REPLAY_LOG_ENTRIES,
        })
    );

    let mut log = BoundedReplayLog::new(3).expect("valid cap");
    for i in 0..5 {
        log.append(make_entry(i));
        assert!(log.invariants_hold());
    }
    assert_eq!(log.entries.len(), 3);
    assert_eq!(log.total_appended, 5);
    assert_eq!(log.total_evicted, 2);
    assert_eq!(log.entries[0].step_index, 2);
    assert_eq!(log.entries[2].step_index, 4);
    assert_eq!(bounded_replay_len_pure(usize::MAX, 10), 10);
}
