#![forbid(unsafe_code)]

use ef_interactive_duel::{
    BoundedReplayLog, InteractiveBoundsError, InteractiveSession, MAX_INTERACTIVE_TURN_NUMBER,
    MAX_REPLAY_LOG_ENTRIES, PlayMode, ReplayEntry, advance_turn_monotonic_pure,
    bounded_replay_len_pure, clamp_legal_action_index_pure, select_legal_action_index_pure,
    validate_action_menu_selection,
};

#[test]
fn interactive_action_menu_turn_and_replay_bounds_fail_closed() {
    assert_eq!(select_legal_action_index_pure(0, 0), None);
    assert_eq!(select_legal_action_index_pure(3, 3), None);
    assert_eq!(select_legal_action_index_pure(2, 3), Some(2));
    assert_eq!(clamp_legal_action_index_pure(99, 0), None);
    assert_eq!(clamp_legal_action_index_pure(99, 3), Some(2));

    assert_eq!(
        validate_action_menu_selection(&[], 0),
        Err(InteractiveBoundsError::EmptyActionMenu)
    );
    assert_eq!(
        advance_turn_monotonic_pure(MAX_INTERACTIVE_TURN_NUMBER, MAX_INTERACTIVE_TURN_NUMBER),
        Err(InteractiveBoundsError::TurnCeilingReached {
            current_turn: MAX_INTERACTIVE_TURN_NUMBER,
            max_turn: MAX_INTERACTIVE_TURN_NUMBER
        })
    );
    assert_eq!(bounded_replay_len_pure(10, 10), 10);

    assert_eq!(
        BoundedReplayLog::new(0),
        Err(InteractiveBoundsError::ZeroReplayCap)
    );
    assert!(matches!(
        BoundedReplayLog::new(MAX_REPLAY_LOG_ENTRIES + 1),
        Err(InteractiveBoundsError::ReplayCapTooLarge { .. })
    ));

    let mut log = BoundedReplayLog::new(2).expect("cap 2");
    for i in 0..4_usize {
        log.append(ReplayEntry {
            step_index: i,
            action_id: format!("act_{i}"),
            turn_number: i as u32,
            phase_label: "main".to_owned(),
            state_digest: i as u64 + 1,
        });
        assert!(log.invariants_hold());
    }
    assert_eq!(log.entries.len(), 2);
    assert_eq!(log.total_evicted, 2);
}

#[test]
fn interactive_session_rejects_control_char_actions_and_preserves_determinism() {
    let mut s1 = InteractiveSession::new(PlayMode::Tutorial, 77).expect("tutorial s1");
    assert!(s1.apply_action("play_land\x00").is_err());
    assert!(s1.apply_action("play\u{202E}land").is_err());
    assert!(s1.replay_log().is_empty());

    let mut s2 = InteractiveSession::new(PlayMode::Tutorial, 77).expect("tutorial s2");
    let o1 = s1.apply_action("play_land").expect("s1 play_land");
    let o2 = s2.apply_action("play_land").expect("s2 play_land");
    assert_eq!(o1.state_digest, o2.state_digest);
}
