//! Integration QA tests for the arena playable slice lifecycle, turn/hand/life
//! and legal-action menu bounds, schedule conflict freedom, and deterministic replay digests.

#![forbid(unsafe_code)]

use ef_arena_playable_slice::{
    DEFAULT_PLAYER_NAME, DEFAULT_SLICE_SEED, DEFAULT_SLICE_STARTING_LIFE, DEFAULT_SLICE_TURN_CAP,
    MAX_SLICE_HAND_SIZE, MAX_SLICE_LIFE, MAX_SLICE_TURNS, MIN_SLICE_LIFE, PlayableArenaSliceReport,
    PlayableSliceError, SLICE_DEFAULT_HAND_LIMIT, SliceBoundsError, SlicePhase,
    apply_life_delta_clamped_pure, build_playable_table_frame, clamp_hand_size_pure,
    clamp_life_total_pure, clamp_slice_turn_cap_pure, run_playable_arena_session,
    run_playable_arena_slice_showcase, run_playable_schedule_audit, validate_hand_size_pure,
    validate_legal_action_index_pure, validate_slice_turn_pure,
};
use ef_arena_table_ux::TacticalClarityMode;
use ef_live_client_loop::ClientScreen;

#[test]
fn turn_loop_hand_limit_life_and_legal_action_menu_bounds() {
    assert_eq!(clamp_slice_turn_cap_pure(0), 1);
    assert_eq!(
        clamp_slice_turn_cap_pure(DEFAULT_SLICE_TURN_CAP),
        DEFAULT_SLICE_TURN_CAP
    );
    assert_eq!(clamp_slice_turn_cap_pure(u32::MAX), MAX_SLICE_TURNS);

    assert_eq!(validate_slice_turn_pure(1, DEFAULT_SLICE_TURN_CAP), Ok(1));
    assert_eq!(
        validate_slice_turn_pure(DEFAULT_SLICE_TURN_CAP, DEFAULT_SLICE_TURN_CAP),
        Ok(DEFAULT_SLICE_TURN_CAP)
    );
    assert_eq!(
        validate_slice_turn_pure(0, DEFAULT_SLICE_TURN_CAP),
        Err(SliceBoundsError::TurnOutOfBounds {
            turn: 0,
            cap: DEFAULT_SLICE_TURN_CAP,
        })
    );
    assert_eq!(
        validate_slice_turn_pure(DEFAULT_SLICE_TURN_CAP + 1, DEFAULT_SLICE_TURN_CAP),
        Err(SliceBoundsError::TurnOutOfBounds {
            turn: DEFAULT_SLICE_TURN_CAP + 1,
            cap: DEFAULT_SLICE_TURN_CAP,
        })
    );

    // Legal-action menu bounds fail closed on empty menu and out-of-range index.
    assert_eq!(
        validate_legal_action_index_pure(0, 0),
        Err(SliceBoundsError::EmptyLegalActionMenu)
    );
    assert_eq!(validate_legal_action_index_pure(0, 4), Ok(0));
    assert_eq!(validate_legal_action_index_pure(3, 4), Ok(3));
    assert_eq!(
        validate_legal_action_index_pure(4, 4),
        Err(SliceBoundsError::LegalActionIndexOutOfBounds {
            index: 4,
            legal_count: 4,
        })
    );

    // Life total clamping and saturating delta safety.
    assert_eq!(
        clamp_life_total_pure(DEFAULT_SLICE_STARTING_LIFE),
        DEFAULT_SLICE_STARTING_LIFE
    );
    assert_eq!(clamp_life_total_pure(i32::MIN), MIN_SLICE_LIFE);
    assert_eq!(clamp_life_total_pure(i32::MAX), MAX_SLICE_LIFE);
    assert_eq!(apply_life_delta_clamped_pure(20, i32::MIN), MIN_SLICE_LIFE);
    assert_eq!(apply_life_delta_clamped_pure(20, i32::MAX), MAX_SLICE_LIFE);

    // Hand limit bounds (default 7-card cleanup / keep ceiling and MAX_SLICE_HAND_SIZE cap).
    assert_eq!(SLICE_DEFAULT_HAND_LIMIT, 7);
    assert_eq!(clamp_hand_size_pure(usize::MAX), MAX_SLICE_HAND_SIZE);
    assert_eq!(validate_hand_size_pure(7, SLICE_DEFAULT_HAND_LIMIT), Ok(7));
    assert_eq!(
        validate_hand_size_pure(8, SLICE_DEFAULT_HAND_LIMIT),
        Err(SliceBoundsError::HandSizeExceeded {
            hand_size: 8,
            cap: SLICE_DEFAULT_HAND_LIMIT,
        })
    );
}

#[test]
fn table_frame_lifecycle_clarity_toggle_and_zero_token_guard() {
    let mut frame =
        build_playable_table_frame(1, 24, TacticalClarityMode::Cinematic3d).expect("frame");
    let represented: u64 = frame.clusters.iter().map(|c| c.count).sum();
    assert_eq!(represented, 24);
    assert_eq!(frame.phase_strip.steps.len(), 12);
    assert_eq!(frame.hand_fan.slots.len(), 3);
    assert_eq!(frame.stack_overlay.total_raw_entries, 2);

    frame.toggle_clarity_mode();
    assert_ne!(frame.clarity_mode, TacticalClarityMode::Cinematic3d);
    assert!(!frame.active_sfx_cues.is_empty());

    assert!(matches!(
        build_playable_table_frame(1, 0, TacticalClarityMode::Cinematic3d),
        Err(PlayableSliceError::InvalidConfig(_))
    ));
}

#[test]
fn full_session_lifecycle_pause_disconnect_rematch_and_digest_determinism() {
    let a =
        run_playable_arena_session(DEFAULT_SLICE_SEED, DEFAULT_PLAYER_NAME).expect("session run a");
    let b =
        run_playable_arena_session(DEFAULT_SLICE_SEED, DEFAULT_PLAYER_NAME).expect("session run b");
    let c = run_playable_arena_session(DEFAULT_SLICE_SEED + 7, DEFAULT_PLAYER_NAME)
        .expect("session run c");

    assert_eq!(a, b);
    assert_eq!(a.session_digest, b.session_digest);
    assert_ne!(a.session_digest, c.session_digest);

    assert_eq!(
        a.phases_traversed,
        vec![
            SlicePhase::Onboarding,
            SlicePhase::TutorialHandHolding,
            SlicePhase::LiveMatchTable,
            SlicePhase::VictorySettled,
            SlicePhase::RematchActive,
            SlicePhase::ReturnedToTitle,
        ]
    );
    assert_eq!(a.screens_visited.first(), Some(&ClientScreen::Title));
    assert_eq!(a.screens_visited.last(), Some(&ClientScreen::Title));
    assert!(a.tutorial.lesson_complete);
    assert!(a.pause_resume_verified);
    assert!(a.disconnect_reconnect_verified);
    assert!(a.all_client_modes_verified);
    assert!(a.rematch_reset_distinct);
    assert_ne!(a.initial_match.match_digest, a.rematch.match_digest);
}

#[test]
fn showcase_and_schedule_audit_are_deterministic_and_json_roundtrip() {
    let audit = run_playable_schedule_audit().expect("schedule audit");
    assert!(audit.all_schedules_conflict_free);
    assert!(audit.hazard_detector_verified);
    assert!(audit.bevy_wave_execution.barrier_flush_verified);

    let r1 = run_playable_arena_slice_showcase().expect("showcase 1");
    let r2 = run_playable_arena_slice_showcase().expect("showcase 2");
    assert!(r1.all_checks_passed);
    assert_eq!(r1, r2);
    assert_eq!(r1.report_digest, r2.report_digest);

    let json = serde_json::to_string(&r1).expect("serialize showcase");
    let restored: PlayableArenaSliceReport = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(restored, r1);
}
