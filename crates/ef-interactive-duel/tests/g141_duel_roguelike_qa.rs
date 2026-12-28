//! G141.88 regression QA for `ef-interactive-duel` Roguelike script progression
//! and `enter_node:` / `pick_draft:` error classification invariants.

#![forbid(unsafe_code)]

use ef_interactive_duel::{
    InteractiveError, InteractiveSession, PlayMode, default_script_for_mode,
    run_scripted_session_with_seed,
};

#[test]
fn roguelike_default_script_leaves_run_active_while_dynamic_walk_completes_run() {
    let script = default_script_for_mode(PlayMode::Roguelike);
    assert_eq!(script.len(), 3);
    assert_eq!(script[0].action_id, "enter_node:0");
    assert_eq!(script[1].action_id, "clear_node");
    assert_eq!(script[2].action_id, "pick_draft:0");

    let run_a = run_scripted_session_with_seed(PlayMode::Roguelike, 777, &script)
        .expect("default roguelike script run A");
    let run_b = run_scripted_session_with_seed(PlayMode::Roguelike, 777, &script)
        .expect("default roguelike script run B");
    assert_eq!(run_a.state_digest, run_b.state_digest);
    assert!(!run_a.session_complete);
    assert_ne!(run_a.final_phase, "run_complete");

    // A static 3-step script previews node entry, combat clear, and draft pick;
    // completing the full run requires following legal DAG transitions dynamically.
    let mut digests = Vec::new();
    for seed in [42_u64, 777_u64, 12_345_u64] {
        let mut session = InteractiveSession::new(PlayMode::Roguelike, seed).expect("roguelike");
        let mut steps = 0usize;
        while !session.is_complete() && steps < 32 {
            let actions = session.legal_actions();
            let next = actions
                .iter()
                .find(|a| a.action_id == "skip_draft")
                .or_else(|| actions.iter().find(|a| a.action_id == "clear_node"))
                .or_else(|| {
                    actions
                        .iter()
                        .find(|a| a.action_id.starts_with("enter_node:"))
                })
                .expect("legal roguelike transition")
                .action_id
                .clone();
            let _ = session.apply_action(&next).expect("apply roguelike step");
            steps += 1;
        }
        assert!(session.is_complete(), "seed {seed} should finish run");
        assert_eq!(session.phase_label(), "run_complete");
        digests.push(session.state_digest());
    }
    assert_ne!(digests[0], digests[1]);
    assert_ne!(digests[1], digests[2]);
}

#[test]
fn enter_node_error_classification_preserves_syntax_vs_domain_errors() {
    let mut session = InteractiveSession::new(PlayMode::Roguelike, 777).expect("roguelike");
    let before_digest = session.state_digest();
    let before_log_len = session.summary_report().replay_log.len();

    for bad_syntax in ["enter_node:", "enter_node:abc", "enter_node:-1"] {
        let err = session.apply_action(bad_syntax);
        assert!(
            matches!(
                err,
                Err(InteractiveError::InvalidAction {
                    mode: PlayMode::Roguelike,
                    ..
                })
            ),
            "expected InvalidAction for {bad_syntax:?}, got {err:?}"
        );
    }

    for unknown_id in ["enter_node:999", "enter_node:4294967295"] {
        let err = session.apply_action(unknown_id);
        assert!(
            matches!(err, Err(InteractiveError::Roguelike(_))),
            "expected Roguelike domain error for {unknown_id:?}, got {err:?}"
        );
    }

    assert_eq!(session.state_digest(), before_digest);
    assert_eq!(session.summary_report().replay_log.len(), before_log_len);

    // While a draft offer is pending, enter_node:<valid> fails with InvalidAction (wrong state).
    let _ = session.apply_action("enter_node:0").expect("enter node 0");
    let _ = session.apply_action("clear_node").expect("clear node 0");
    let offer_digest = session.state_digest();
    let state_err = session.apply_action("enter_node:1");
    assert!(matches!(
        state_err,
        Err(InteractiveError::InvalidAction {
            mode: PlayMode::Roguelike,
            ..
        })
    ));
    assert_eq!(session.state_digest(), offer_digest);
}

#[test]
fn roguelike_draft_pick_bounds_preserve_pending_offer_on_error() {
    let mut session = InteractiveSession::new(PlayMode::Roguelike, 777).expect("roguelike");
    let _ = session.apply_action("enter_node:0").expect("enter node 0");
    let _ = session.apply_action("clear_node").expect("clear node 0");

    for bad_pick in ["pick_draft:", "pick_draft:abc", "pick_draft:99"] {
        let err = session.apply_action(bad_pick);
        assert!(
            matches!(
                err,
                Err(InteractiveError::InvalidAction {
                    mode: PlayMode::Roguelike,
                    ..
                })
            ),
            "expected InvalidAction for {bad_pick:?}, got {err:?}"
        );
    }

    // Pending offer must remain intact so a valid pick succeeds right after rejected inputs.
    let picked = session
        .apply_action("pick_draft:0")
        .expect("valid pick after errors");
    assert!(picked.emitted_cues.iter().any(|c| c == "du.draft.picked"));
}
