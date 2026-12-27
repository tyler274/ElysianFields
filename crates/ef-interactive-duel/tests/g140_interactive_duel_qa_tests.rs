//! Integration QA tests for `ef-interactive-duel`.
//!
//! Covers unified `InteractiveSession` modes, legal-action menus and bounds,
//! deterministic replay logs, guidance toggling, `SaveProfileV1` round-trips,
//! and serde serialization contracts.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_interactive_duel::{
    BoundedReplayLog, DEFAULT_PLAYER_ID, DEFAULT_REPLAY_LOG_CAP, DEFAULT_SESSION_SEED,
    INTERACTIVE_DUEL_BOUNDS_KANI_HARNESS_COUNT, InteractiveBoundsError,
    InteractiveDuelShowcaseReport, InteractiveError, InteractiveSession, InteractiveSessionReport,
    MAX_INTERACTIVE_TURN_NUMBER, MAX_LEGAL_ACTION_MENU_ITEMS, MAX_REPLAY_LOG_ENTRIES, PlayMode,
    ScriptedAction, default_script_for_mode, run_interactive_duel_showcase,
    run_scripted_session_with_seed, validate_action_menu_selection,
};
use ef_mtg_tutorial::GuidanceLevel;
use ef_playable_shell::{LaunchModeId, SAVE_PROFILE_SCHEMA_V1, SaveProfileV1, ShellError};

#[test]
fn all_six_play_modes_expose_unique_metadata_and_launch_mappings() {
    assert_eq!(PlayMode::ALL.len(), 6);
    let mut slugs = BTreeSet::new();
    let mut labels = BTreeSet::new();

    for mode in PlayMode::ALL {
        assert!(!mode.slug().is_empty());
        assert!(mode.slug().is_ascii());
        assert!(!mode.label().is_empty());
        assert!(mode.label().is_ascii());
        assert!(slugs.insert(mode.slug()), "duplicate slug: {}", mode.slug());
        assert!(
            labels.insert(mode.label()),
            "duplicate label: {}",
            mode.label()
        );

        let encoded = serde_json::to_string(&mode).expect("serialize play mode");
        let expected_serde = match mode {
            PlayMode::PvPvE => "\"pv_pv_e\"".to_owned(),
            other => format!("\"{}\"", other.slug()),
        };
        assert_eq!(encoded, expected_serde);
        let decoded: PlayMode = serde_json::from_str(&encoded).expect("deserialize play mode");
        assert_eq!(decoded, mode);
    }

    assert_eq!(
        PlayMode::Tutorial.launch_mode_id(),
        LaunchModeId::StoryCampaign
    );
    assert_eq!(
        PlayMode::Story.launch_mode_id(),
        LaunchModeId::StoryCampaign
    );
    assert_eq!(
        PlayMode::Commander.launch_mode_id(),
        LaunchModeId::CommanderPod
    );
    assert_eq!(
        PlayMode::Roguelike.launch_mode_id(),
        LaunchModeId::RoguelikeEndgame
    );
    assert_eq!(
        PlayMode::PvPvE.launch_mode_id(),
        LaunchModeId::PvpveBetrayal
    );
    assert_eq!(
        PlayMode::Stage3d.launch_mode_id(),
        LaunchModeId::TheaterArchive
    );
}

#[test]
fn all_six_modes_expose_non_empty_bounded_legal_action_menus_with_tooltips() {
    for mode in PlayMode::ALL {
        let session = InteractiveSession::new(mode, DEFAULT_SESSION_SEED).expect("new session");
        assert_eq!(session.mode(), mode);
        assert_eq!(session.seed(), DEFAULT_SESSION_SEED);
        assert!(!session.is_complete());
        assert!(session.replay_log().is_empty());
        assert!(session.turn_number() >= 1);
        assert!(session.turn_number() <= MAX_INTERACTIVE_TURN_NUMBER);
        assert!(!session.phase_label().is_empty());
        assert!(!session.emitted_cues().is_empty());

        let actions = session.legal_actions();
        assert!(!actions.is_empty(), "expected legal actions for {mode:?}");
        assert!(
            actions.len() <= MAX_LEGAL_ACTION_MENU_ITEMS,
            "action menu exceeded bound for {mode:?}: {}",
            actions.len()
        );

        let mut action_ids = BTreeSet::new();
        for (idx, action) in actions.iter().enumerate() {
            assert!(!action.action_id.is_empty());
            assert!(
                action_ids.insert(action.action_id.clone()),
                "duplicate action_id `{}` in {mode:?}",
                action.action_id
            );
            assert!(!action.label.is_empty());
            assert!(!action.description.is_empty());
            assert!(!action.cr_rule_ref.is_empty());
            assert!(!action.tooltip.headline.is_empty());

            let selected = validate_action_menu_selection(&actions, idx).expect("valid index");
            assert_eq!(selected.action_id, action.action_id);
        }

        assert_eq!(
            validate_action_menu_selection(&actions, actions.len()),
            Err(InteractiveBoundsError::ActionIndexOutOfBounds {
                index: actions.len(),
                count: actions.len(),
            })
        );
    }
}

#[test]
fn all_six_modes_step_through_default_scripts_with_contiguous_replay_digests() {
    for mode in PlayMode::ALL {
        let mut session = InteractiveSession::new(mode, DEFAULT_SESSION_SEED).expect("session");
        let script = default_script_for_mode(mode);
        assert!(!script.is_empty());

        for (expected_idx, step) in script.iter().enumerate() {
            if let Some(enabled) = step.toggle_guidance {
                session.toggle_tutorial_guidance(enabled);
            }
            let outcome = session.apply_action(&step.action_id).unwrap_or_else(|err| {
                panic!("mode {mode:?} step `{}` failed: {err}", step.action_id)
            });

            assert_eq!(outcome.action_id, step.action_id);
            assert_eq!(outcome.step_index, expected_idx);
            assert_eq!(outcome.turn_number, session.turn_number());
            assert!(outcome.turn_number <= MAX_INTERACTIVE_TURN_NUMBER);
            assert_eq!(outcome.phase_label, session.phase_label());
            assert!(!outcome.summary.is_empty());
            assert_ne!(outcome.state_digest, 0);
            assert_eq!(outcome.state_digest, session.state_digest());
            assert_eq!(outcome.session_complete, session.is_complete());
        }

        let log = session.replay_log();
        assert_eq!(log.len(), script.len());
        for (idx, entry) in log.iter().enumerate() {
            assert_eq!(entry.step_index, idx);
            assert_eq!(entry.action_id, script[idx].action_id);
            assert_ne!(entry.state_digest, 0);
        }
        assert_eq!(
            log.last().map(|e| e.state_digest),
            Some(session.state_digest())
        );

        let report = session.summary_report();
        assert_eq!(report.actions_executed, script.len());
        assert_eq!(report.session_complete, session.is_complete());
        assert_eq!(report.state_digest, session.state_digest());

        if session.is_complete() {
            assert!(session.legal_actions().is_empty());
            assert_eq!(report.legal_actions_remaining, 0);
        } else {
            assert!(!session.legal_actions().is_empty());
            assert_eq!(
                report.legal_actions_remaining,
                session.legal_actions().len()
            );
        }
    }
}

#[test]
fn replay_determinism_holds_across_all_six_modes_and_varies_by_seed() {
    let seed_a = DEFAULT_SESSION_SEED;
    let seed_b = DEFAULT_SESSION_SEED.wrapping_add(17);

    for mode in PlayMode::ALL {
        let script = default_script_for_mode(mode);
        let run_a1 = run_scripted_session_with_seed(mode, seed_a, &script).expect("run a1");
        let run_a2 = run_scripted_session_with_seed(mode, seed_a, &script).expect("run a2");
        let run_b = run_scripted_session_with_seed(mode, seed_b, &script).expect("run b");

        assert_eq!(run_a1.state_digest, run_a2.state_digest);
        assert_eq!(run_a1.replay_log, run_a2.replay_log);
        assert_eq!(run_a1.emitted_cues, run_a2.emitted_cues);
        assert_eq!(run_a1.save_checksum_fnv1a64, run_a2.save_checksum_fnv1a64);
        assert_ne!(run_a1.state_digest, run_b.state_digest);
    }

    let showcase = run_interactive_duel_showcase();
    assert!(showcase.all_passed);
    assert_eq!(showcase.seed, DEFAULT_SESSION_SEED);
    assert_eq!(showcase.modes_exercised, PlayMode::ALL.len());
    assert!(showcase.guidance_toggle_verified);
    assert!(showcase.all_replays_deterministic);
    assert!(showcase.all_saves_verified);
    assert_eq!(showcase.mode_summaries.len(), PlayMode::ALL.len());
}

#[test]
fn guidance_toggle_roundtrip_preserves_progress_across_all_modes() {
    for mode in PlayMode::ALL {
        let mut session = InteractiveSession::new(mode, 4242).expect("session");
        let first_action = session.legal_actions()[0].action_id.clone();
        let _ = session.apply_action(&first_action).expect("first action");
        let replay_len_before = session.replay_log().len();
        assert_eq!(replay_len_before, 1);

        session.toggle_tutorial_guidance(false);
        assert!(!session.tutorial_guidance_enabled());
        assert_eq!(session.guidance_level(), GuidanceLevel::Experienced);
        assert_eq!(session.replay_log().len(), replay_len_before);
        let digest_off = session.state_digest();

        session.toggle_tutorial_guidance(true);
        assert!(session.tutorial_guidance_enabled());
        let expected_on = match mode {
            PlayMode::Tutorial => GuidanceLevel::HandHeld,
            _ => GuidanceLevel::ContextualHints,
        };
        assert_eq!(session.guidance_level(), expected_on);
        assert_eq!(session.replay_log().len(), replay_len_before);
        let digest_on = session.state_digest();

        assert_ne!(digest_off, digest_on);
    }
}

#[test]
fn save_profile_roundtrip_and_tamper_rejection_across_all_six_modes() {
    for mode in PlayMode::ALL {
        let mut session = InteractiveSession::new(mode, DEFAULT_SESSION_SEED).expect("session");
        for step in default_script_for_mode(mode) {
            if let Some(enabled) = step.toggle_guidance {
                session.toggle_tutorial_guidance(enabled);
            }
            let _ = session.apply_action(&step.action_id).expect("apply step");
        }

        let bytes = session.save_snapshot_bytes().expect("save bytes");
        assert!(!bytes.is_empty());

        let decoded = SaveProfileV1::decode_and_verify(&bytes).expect("decode verified");
        assert_eq!(decoded.schema_version, SAVE_PROFILE_SCHEMA_V1);
        assert_eq!(decoded.player_id, DEFAULT_PLAYER_ID);
        assert_ne!(decoded.checksum_fnv1a64, 0);

        let restored = InteractiveSession::from_saved_profile(mode, DEFAULT_SESSION_SEED, &bytes)
            .expect("restore session");
        assert_eq!(
            restored.profile().checksum_fnv1a64,
            decoded.checksum_fnv1a64
        );
        assert_eq!(
            restored.profile().cleared_volume_count(),
            session.profile().cleared_volume_count()
        );
        assert_eq!(
            restored.profile().tutorial.completed_lesson_ids,
            session.profile().tutorial.completed_lesson_ids
        );
        assert!(restored.replay_log().is_empty());

        let mut tampered: SaveProfileV1 = serde_json::from_slice(&bytes).expect("parse profile");
        tampered.checksum_fnv1a64 ^= 0xA5;
        let bad_bytes = serde_json::to_vec(&tampered).expect("encode tampered");
        assert!(matches!(
            InteractiveSession::from_saved_profile(mode, DEFAULT_SESSION_SEED, &bad_bytes),
            Err(InteractiveError::Shell(
                ShellError::SaveChecksumMismatch { .. }
            ))
        ));
    }

    assert!(InteractiveSession::from_saved_profile(PlayMode::Story, 1, b"{not-json").is_err());
}

#[test]
fn session_report_and_bounded_replay_log_json_roundtrip() {
    assert_eq!(INTERACTIVE_DUEL_BOUNDS_KANI_HARNESS_COUNT, 2);
    const { assert!(DEFAULT_REPLAY_LOG_CAP <= MAX_REPLAY_LOG_ENTRIES) };

    let script = default_script_for_mode(PlayMode::PvPvE);
    let report = run_scripted_session_with_seed(PlayMode::PvPvE, DEFAULT_SESSION_SEED, &script)
        .expect("run");
    let report_json = serde_json::to_string(&report).expect("serialize report");
    let report_back: InteractiveSessionReport =
        serde_json::from_str(&report_json).expect("deserialize report");
    assert_eq!(report_back, report);

    let showcase = run_interactive_duel_showcase();
    let showcase_json = serde_json::to_string(&showcase).expect("serialize showcase");
    let showcase_back: InteractiveDuelShowcaseReport =
        serde_json::from_str(&showcase_json).expect("deserialize showcase");
    assert_eq!(showcase_back, showcase);

    let mut default_log = BoundedReplayLog::new(DEFAULT_REPLAY_LOG_CAP).expect("default cap log");
    let mut tiny_log = BoundedReplayLog::new(2).expect("tiny cap log");
    for entry in &report.replay_log {
        default_log.append(entry.clone());
        tiny_log.append(entry.clone());
        assert!(default_log.invariants_hold());
        assert!(tiny_log.invariants_hold());
    }
    assert_eq!(default_log.entries.len(), report.replay_log.len());
    assert_eq!(default_log.total_evicted, 0);
    assert_eq!(tiny_log.entries.len(), 2);
    assert_eq!(tiny_log.total_evicted, (report.replay_log.len() - 2) as u64);
    assert_eq!(
        tiny_log.entries[1].action_id,
        report.replay_log.last().expect("last").action_id
    );

    let log_json = serde_json::to_string(&tiny_log).expect("serialize log");
    let log_back: BoundedReplayLog = serde_json::from_str(&log_json).expect("deserialize log");
    assert_eq!(log_back, tiny_log);
}

#[test]
fn stage3d_one_shot_actions_and_error_messages_stay_ascii_clean() {
    let mut session = InteractiveSession::new(PlayMode::Stage3d, 314).expect("stage3d");
    let _ = session
        .apply_action("probe_spoiler_block")
        .expect("probe spoiler");
    assert!(
        !session
            .legal_actions()
            .iter()
            .any(|a| a.action_id == "probe_spoiler_block")
    );
    let _ = session.apply_action("instant_skip").expect("instant skip");
    assert!(
        !session
            .legal_actions()
            .iter()
            .any(|a| a.action_id == "instant_skip")
    );

    let repeat_skip = session
        .apply_action("instant_skip")
        .expect("second instant skip stays idempotent");
    assert!(!repeat_skip.session_complete);
    assert!(
        repeat_skip
            .emitted_cues
            .iter()
            .any(|c| c == "stage3d.skip.0ms")
    );

    let invalid = session
        .apply_action("unknown_stage3d_action")
        .expect_err("unknown action rejected");
    assert!(matches!(
        invalid,
        InteractiveError::InvalidAction {
            mode: PlayMode::Stage3d,
            ..
        }
    ));
    let invalid_msg = invalid.to_string();
    assert!(!invalid_msg.is_empty());
    assert!(invalid_msg.is_ascii());

    let scripted_with_guidance = ScriptedAction::with_guidance("toggle_clarity", false);
    let encoded = serde_json::to_string(&scripted_with_guidance).expect("serialize scripted");
    let decoded: ScriptedAction = serde_json::from_str(&encoded).expect("deserialize scripted");
    assert_eq!(decoded, scripted_with_guidance);
}
