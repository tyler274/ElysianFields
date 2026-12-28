#![forbid(unsafe_code)]
//! End-to-end verification of all 6 playable interactive modes, replay determinism,
//! checksummed `SaveProfileV1` persistence round-trips, `0 ms` skip cues, and bounds guards.

use ef_interactive_duel::{
    BoundedReplayLog, DEFAULT_PLAYER_ID, DEFAULT_SESSION_SEED, InteractiveError,
    InteractiveSession, PlayMode, ReplayEntry, default_script_for_mode,
    run_interactive_duel_showcase, run_scripted_session_with_seed, validate_action_menu_selection,
};
use ef_mtg_tutorial::GuidanceLevel;

#[test]
fn all_six_play_modes_complete_deterministically_with_save_roundtrip() {
    assert_eq!(PlayMode::ALL.len(), 6);

    let mut mode_digests = Vec::with_capacity(PlayMode::ALL.len());
    for mode in PlayMode::ALL {
        let script = default_script_for_mode(mode);
        assert!(!script.is_empty(), "mode {mode:?} must define a script");

        let report_a = run_scripted_session_with_seed(mode, DEFAULT_SESSION_SEED, &script)
            .expect("first scripted run must succeed");
        let report_b = run_scripted_session_with_seed(mode, DEFAULT_SESSION_SEED, &script)
            .expect("second scripted run must succeed");

        assert_eq!(report_a.mode, mode);
        assert_eq!(
            report_a.session_complete,
            mode != PlayMode::Roguelike,
            "mode {mode:?} completion expectation mismatch"
        );
        assert_eq!(report_a.actions_executed, script.len());
        assert_eq!(report_a.replay_log.len(), script.len());
        assert_eq!(report_a.state_digest, report_b.state_digest);
        assert_eq!(report_a.replay_log, report_b.replay_log);
        assert_eq!(
            report_a.save_checksum_fnv1a64,
            report_b.save_checksum_fnv1a64
        );
        assert!(!mode_digests.contains(&report_a.state_digest));
        mode_digests.push(report_a.state_digest);

        for (expected_idx, entry) in report_a.replay_log.iter().enumerate() {
            assert_eq!(entry.step_index, expected_idx);
            assert_eq!(entry.action_id, script[expected_idx].action_id);
        }

        let mut session =
            InteractiveSession::new(mode, DEFAULT_SESSION_SEED).expect("session must initialize");
        assert_eq!(session.profile().player_id, DEFAULT_PLAYER_ID);
        for step in &script {
            if let Some(enabled) = step.toggle_guidance {
                session.toggle_tutorial_guidance(enabled);
            }
            let _ = session
                .apply_action(&step.action_id)
                .expect("scripted step must succeed");
        }
        assert_eq!(session.is_complete(), mode != PlayMode::Roguelike);
        if session.is_complete() {
            assert!(matches!(
                session.apply_action(&script[0].action_id),
                Err(InteractiveError::SessionComplete { mode: err_mode }) if err_mode == mode
            ));
        }

        let saved_bytes = session
            .save_snapshot_bytes()
            .expect("save snapshot bytes must encode cleanly");
        let restored =
            InteractiveSession::from_saved_profile(mode, DEFAULT_SESSION_SEED, &saved_bytes)
                .expect("saved profile must restore cleanly");
        assert_eq!(
            restored.profile().checksum_fnv1a64,
            session.profile().checksum_fnv1a64
        );
        assert_eq!(restored.profile().player_id, DEFAULT_PLAYER_ID);

        let mut tampered = saved_bytes;
        tampered[0] ^= 0xFF;
        assert!(
            InteractiveSession::from_saved_profile(mode, DEFAULT_SESSION_SEED, &tampered).is_err(),
            "tampered save bytes must fail checksum verification for {mode:?}"
        );
    }

    let showcase = run_interactive_duel_showcase();
    assert!(showcase.all_passed);
    assert_eq!(showcase.modes_exercised, 6);
    assert!(showcase.all_replays_deterministic);
    assert!(showcase.all_saves_verified);
    assert!(showcase.guidance_toggle_verified);
}

#[test]
fn invalid_actions_guidance_toggle_stage3d_skip_and_menu_bounds_hold() {
    let mut tutorial =
        InteractiveSession::new(PlayMode::Tutorial, DEFAULT_SESSION_SEED).expect("tutorial");
    assert!(matches!(
        tutorial.apply_action("nonexistent_action_id"),
        Err(InteractiveError::InvalidAction {
            mode: PlayMode::Tutorial,
            ..
        })
    ));
    let before_turn = tutorial.turn_number();
    tutorial.toggle_tutorial_guidance(false);
    assert!(!tutorial.tutorial_guidance_enabled());
    assert_eq!(tutorial.guidance_level(), GuidanceLevel::Experienced);
    tutorial.toggle_tutorial_guidance(true);
    assert!(tutorial.tutorial_guidance_enabled());
    assert_eq!(tutorial.guidance_level(), GuidanceLevel::HandHeld);
    assert_eq!(tutorial.turn_number(), before_turn);

    let stage3d_report = run_scripted_session_with_seed(
        PlayMode::Stage3d,
        DEFAULT_SESSION_SEED,
        &default_script_for_mode(PlayMode::Stage3d),
    )
    .expect("stage3d scripted run");
    assert!(stage3d_report.session_complete);
    assert!(!stage3d_report.emitted_cues.is_empty());

    let actions = tutorial.legal_actions();
    assert!(!actions.is_empty());
    assert!(validate_action_menu_selection(&[], 0).is_err());
    assert!(validate_action_menu_selection(&actions, usize::MAX).is_err());
    assert_eq!(
        validate_action_menu_selection(&actions, 0)
            .expect("valid index")
            .action_id,
        actions[0].action_id
    );

    let mut bounded = BoundedReplayLog::new(2).expect("valid cap");
    for idx in 0..5_usize {
        bounded.append(ReplayEntry {
            step_index: idx,
            action_id: format!("step_{idx}"),
            turn_number: 1,
            phase_label: "Main".to_owned(),
            state_digest: idx as u64,
        });
    }
    assert_eq!(bounded.entries.len(), 2);
    assert!(bounded.invariants_hold());
}
