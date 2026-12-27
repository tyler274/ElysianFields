#![forbid(unsafe_code)]
//! Regression tests for the G140 audit of `ef-interactive-duel`.

use ef_interactive_duel::{
    BoundedReplayLog, InteractiveError, InteractiveSession, PlayMode, ReplayEntry,
    default_script_for_mode,
};

#[test]
fn bounded_replay_log_append_does_not_panic_when_cap_is_zero() {
    let mut log = BoundedReplayLog {
        cap: 0,
        entries: Vec::new(),
        total_appended: 0,
        total_evicted: 0,
    };
    log.append(ReplayEntry {
        step_index: 0,
        action_id: "pass_priority".to_owned(),
        turn_number: 1,
        phase_label: "Main1".to_owned(),
        state_digest: 42,
    });
    assert!(log.entries.is_empty());
    assert_eq!(log.total_appended, 0);
    assert_eq!(log.total_evicted, 0);
    assert!(log.invariants_hold());
}

#[test]
fn roguelike_invalid_draft_pick_preserves_pending_offer() {
    let mut session = InteractiveSession::new(PlayMode::Roguelike, 777).expect("roguelike");
    let _ = session.apply_action("enter_node:0").expect("enter node");
    let _ = session.apply_action("clear_node").expect("clear node");

    let err = session
        .apply_action("pick_draft:99")
        .expect_err("out-of-range draft pick must fail");
    assert!(matches!(
        err,
        InteractiveError::InvalidAction {
            mode: PlayMode::Roguelike,
            ..
        }
    ));
    assert!(
        session
            .legal_actions()
            .iter()
            .any(|a| a.action_id == "pick_draft:0")
    );
    let picked = session
        .apply_action("pick_draft:0")
        .expect("pending offer must still be available");
    assert!(picked.emitted_cues.iter().any(|c| c == "du.draft.picked"));
}

#[test]
fn from_saved_profile_preserves_verified_state_and_starts_fresh_replay_log() {
    let mut session = InteractiveSession::new(PlayMode::Story, 123).expect("story");
    for step in default_script_for_mode(PlayMode::Story) {
        let _ = session.apply_action(&step.action_id).expect("story step");
    }
    let bytes = session.save_snapshot_bytes().expect("save bytes");
    let expected_clears = session.profile().cleared_volume_count();
    let expected_checksum = session.profile().checksum_fnv1a64;

    let restored = InteractiveSession::from_saved_profile(PlayMode::Story, 123, &bytes)
        .expect("restore profile");
    assert_eq!(restored.profile().cleared_volume_count(), expected_clears);
    assert_eq!(restored.profile().checksum_fnv1a64, expected_checksum);
    assert!(restored.replay_log().is_empty());
    assert!(!restored.is_complete());
}
