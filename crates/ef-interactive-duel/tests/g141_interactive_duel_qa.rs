//! QA tests covering `ef-interactive-duel` bounds and replay-log eviction,
//! malformed save-profile rejections, invalid action guards, and
//! replay/save-profile determinism across interactive modes.

#![forbid(unsafe_code)]

use ef_interactive_duel::{
    BoundedReplayLog, DEFAULT_SESSION_SEED, InteractiveBoundsError, InteractiveError,
    InteractiveSession, MAX_INTERACTIVE_TURN_NUMBER, MAX_REPLAY_LOG_ENTRIES, PlayMode, ReplayEntry,
    advance_turn_monotonic_pure, clamp_turn_number_pure, default_script_for_mode,
    run_scripted_session_with_seed, validate_action_menu_selection,
};
use ef_playable_shell::{MAX_SAVE_PAYLOAD_BYTES, SaveProfileV1, ShellError};

#[test]
fn replay_log_cap_eviction_empty_menu_and_turn_ceiling_guards() {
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
    assert_eq!(
        BoundedReplayLog::new(usize::MAX),
        Err(InteractiveBoundsError::ReplayCapTooLarge {
            cap: usize::MAX,
            max: MAX_REPLAY_LOG_ENTRIES,
        })
    );

    let mut log = BoundedReplayLog::new(3).expect("bounded log");
    for step in 0..10 {
        log.append(ReplayEntry {
            step_index: step,
            action_id: format!("act_{step}"),
            turn_number: (step as u32) + 1,
            phase_label: "main".to_owned(),
            state_digest: (step as u64) + 100,
        });
        assert!(log.invariants_hold());
        assert!(log.entries.len() <= 3);
    }
    assert_eq!(log.total_appended, 10);
    assert_eq!(log.total_evicted, 7);
    assert_eq!(log.entries[0].step_index, 7);
    assert_eq!(log.entries[2].step_index, 9);

    assert_eq!(
        validate_action_menu_selection(&[], 0),
        Err(InteractiveBoundsError::EmptyActionMenu)
    );
    assert_eq!(
        advance_turn_monotonic_pure(MAX_INTERACTIVE_TURN_NUMBER, MAX_INTERACTIVE_TURN_NUMBER),
        Err(InteractiveBoundsError::TurnCeilingReached {
            current_turn: MAX_INTERACTIVE_TURN_NUMBER,
            max_turn: MAX_INTERACTIVE_TURN_NUMBER,
        })
    );
    assert_eq!(
        advance_turn_monotonic_pure(u32::MAX, u32::MAX),
        Err(InteractiveBoundsError::TurnCeilingReached {
            current_turn: u32::MAX,
            max_turn: u32::MAX,
        })
    );
    assert_eq!(
        clamp_turn_number_pure(u32::MAX, MAX_INTERACTIVE_TURN_NUMBER),
        MAX_INTERACTIVE_TURN_NUMBER
    );
}

#[test]
fn malformed_oversized_and_schema_mismatched_saved_profiles_fail_closed() {
    let malformed: [&[u8]; 4] = [b"", b"null", b"[]", b"\xff\xfe"];
    for raw in malformed {
        assert!(matches!(
            InteractiveSession::from_saved_profile(PlayMode::Story, DEFAULT_SESSION_SEED, raw),
            Err(InteractiveError::Shell(ShellError::SaveSerialization(_)))
        ));
    }

    let oversized = vec![b'{'; MAX_SAVE_PAYLOAD_BYTES + 1];
    assert!(matches!(
        InteractiveSession::from_saved_profile(PlayMode::Story, DEFAULT_SESSION_SEED, &oversized),
        Err(InteractiveError::Shell(
            ShellError::SavePayloadTooLarge { .. }
        ))
    ));

    let mut session = InteractiveSession::new(PlayMode::Tutorial, 7).expect("session");
    let valid_bytes = session.save_snapshot_bytes().expect("save");

    // Wrong schema version fails closed with SaveSchemaMismatch.
    let mut bad_schema: SaveProfileV1 = serde_json::from_slice(&valid_bytes).expect("parse");
    bad_schema.schema_version = 99;
    let bad_schema_bytes = serde_json::to_vec(&bad_schema).expect("encode");
    assert!(matches!(
        InteractiveSession::from_saved_profile(PlayMode::Tutorial, 7, &bad_schema_bytes),
        Err(InteractiveError::Shell(ShellError::SaveSchemaMismatch {
            expected: 1,
            found: 99,
        }))
    ));

    // Mutating campaign_clear_bitset without resealing fails checksum.
    let mut tampered: SaveProfileV1 = serde_json::from_slice(&valid_bytes).expect("parse");
    tampered.campaign_clear_bitset |= 1;
    let tampered_bytes = serde_json::to_vec(&tampered).expect("encode");
    assert!(matches!(
        InteractiveSession::from_saved_profile(PlayMode::Tutorial, 7, &tampered_bytes),
        Err(InteractiveError::Shell(
            ShellError::SaveChecksumMismatch { .. }
        ))
    ));
}

#[test]
fn invalid_action_inputs_and_post_completion_calls_leave_replay_log_untouched() {
    let mut rl = InteractiveSession::new(PlayMode::Roguelike, 123).expect("roguelike");
    for bad in ["", "   ", "enter_node:abc", "pick_draft:999"] {
        assert!(matches!(
            rl.apply_action(bad),
            Err(InteractiveError::InvalidAction {
                mode: PlayMode::Roguelike,
                ..
            })
        ));
    }
    assert!(matches!(
        rl.apply_action("enter_node:999"),
        Err(InteractiveError::Roguelike(_))
    ));
    assert!(rl.replay_log().is_empty());

    // All terminal default scripts reject subsequent actions with SessionComplete.
    for mode in [
        PlayMode::Tutorial,
        PlayMode::Story,
        PlayMode::Commander,
        PlayMode::PvPvE,
        PlayMode::Stage3d,
    ] {
        let mut session = InteractiveSession::new(mode, DEFAULT_SESSION_SEED).expect("session");
        for step in default_script_for_mode(mode) {
            if let Some(enabled) = step.toggle_guidance {
                session.toggle_tutorial_guidance(enabled);
            }
            let _ = session.apply_action(&step.action_id).expect("step ok");
        }
        assert!(session.is_complete(), "expected {mode:?} to complete");
        let len_done = session.replay_log().len();
        assert_eq!(
            session.apply_action("pass_priority"),
            Err(InteractiveError::SessionComplete { mode })
        );
        assert_eq!(session.replay_log().len(), len_done);
    }
}

#[test]
fn step_by_step_digest_matches_script_runner_and_sessions_stay_isolated() {
    for mode in [
        PlayMode::Tutorial,
        PlayMode::Story,
        PlayMode::Commander,
        PlayMode::PvPvE,
        PlayMode::Stage3d,
    ] {
        let script = default_script_for_mode(mode);
        let report =
            run_scripted_session_with_seed(mode, DEFAULT_SESSION_SEED, &script).expect("report");

        let mut manual = InteractiveSession::new(mode, DEFAULT_SESSION_SEED).expect("manual");
        let mut last_digest = 0_u64;
        for step in &script {
            if let Some(enabled) = step.toggle_guidance {
                manual.toggle_tutorial_guidance(enabled);
            }
            last_digest = manual
                .apply_action(&step.action_id)
                .expect("step")
                .state_digest;
        }
        assert_eq!(last_digest, report.state_digest);

        // Fresh session with the same seed starts clean and isolated from completed state.
        let fresh = InteractiveSession::new(mode, DEFAULT_SESSION_SEED).expect("fresh");
        assert!(!fresh.is_complete());
        assert!(fresh.replay_log().is_empty());
        assert_eq!(fresh.profile().cleared_volume_count(), 0);
        assert_ne!(fresh.state_digest(), manual.state_digest());
    }
}
