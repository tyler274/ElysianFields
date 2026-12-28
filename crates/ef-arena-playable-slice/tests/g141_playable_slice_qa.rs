//! QA tests covering `ef-arena-playable-slice` frame token caps, pure bounds
//! edge cases, replay/player-name determinism, and ECS/swarm conservation.

#![forbid(unsafe_code)]

use ef_arena_playable_slice::{
    DEFAULT_PLAYER_NAME, DEFAULT_SLICE_SEED, MAX_PLAYABLE_FRAME_TOKENS, MAX_SLICE_HAND_SIZE,
    MAX_SLICE_LIFE, MAX_SLICE_TURNS, MIN_SLICE_LIFE, PlayableArenaSliceReport, PlayableSliceError,
    SWARM_TOKEN_COUNT, SliceBoundsError, apply_life_delta_clamped_pure,
    build_playable_slice_schedule, build_playable_table_frame, build_unsynced_slice_hazard_probe,
    clamp_hand_size_pure, clamp_life_total_pure, clamp_slice_turn_cap_pure,
    run_bevy_wave_execution_check, run_playable_arena_session, run_playable_arena_slice_showcase,
    run_playable_arena_slice_showcase_json, run_playable_schedule_audit, run_swarm_clarity_bridge,
    validate_hand_size_pure, validate_legal_action_index_pure, validate_slice_turn_pure,
};
use ef_arena_table_ux::TacticalClarityMode;
use ef_arena_telemetry_hud::ColorVisionProfile;
use ef_ecs_verifier::{ConflictKind, verify_schedule};

#[test]
fn table_frame_token_cap_boundaries_and_extreme_match_indices() {
    // Minimum valid token count = 1.
    let single = build_playable_table_frame(1, 1, TacticalClarityMode::Cinematic3d)
        .expect("single-token frame");
    assert_eq!(single.clusters.iter().map(|c| c.count).sum::<u64>(), 1);
    assert_eq!(single.hand_fan.slots.len(), 3);
    assert_eq!(single.phase_strip.steps.len(), 12);

    // Zero, over-cap, and u32::MAX fail closed with InvalidConfig.
    for bad in [0_u32, MAX_PLAYABLE_FRAME_TOKENS + 1, u32::MAX] {
        assert!(matches!(
            build_playable_table_frame(1, bad, TacticalClarityMode::TacticalFlatOverlay),
            Err(PlayableSliceError::InvalidConfig(_))
        ));
    }

    // Extreme match indices (0 and u32::MAX) stay safe with saturating ID arithmetic.
    let zero_idx =
        build_playable_table_frame(0, 4, TacticalClarityMode::Cinematic3d).expect("match 0");
    let max_idx = build_playable_table_frame(u32::MAX, 4, TacticalClarityMode::Cinematic3d)
        .expect("match u32::MAX");
    assert_eq!(zero_idx.clusters.iter().map(|c| c.count).sum::<u64>(), 4);
    assert_eq!(max_idx.clusters.iter().map(|c| c.count).sum::<u64>(), 4);
    assert_eq!(
        zero_idx.arrows.visible_arrows[0].arrow_id, 701,
        "match 0 base ID starts cleanly at 0"
    );
    assert!(max_idx.arrows.visible_arrows[0].arrow_id > zero_idx.arrows.visible_arrows[0].arrow_id);

    // Exact upper cap builds cleanly and conserves token count.
    let at_cap = build_playable_table_frame(
        2,
        MAX_PLAYABLE_FRAME_TOKENS,
        TacticalClarityMode::TacticalFlatOverlay,
    )
    .expect("max-cap frame");
    assert_eq!(
        at_cap.clusters.iter().map(|c| c.count).sum::<u64>(),
        u64::from(MAX_PLAYABLE_FRAME_TOKENS)
    );
}

#[test]
fn slice_bounds_edge_cases_and_clamp_idempotence() {
    // Turn cap clamps 0 -> 1 and u32::MAX -> MAX_SLICE_TURNS idempotently.
    for raw_cap in [0_u32, 1, 20, MAX_SLICE_TURNS, MAX_SLICE_TURNS + 1, u32::MAX] {
        let clamped = clamp_slice_turn_cap_pure(raw_cap);
        assert!((1..=MAX_SLICE_TURNS).contains(&clamped));
        assert_eq!(clamp_slice_turn_cap_pure(clamped), clamped);
    }
    assert_eq!(validate_slice_turn_pure(1, 0), Ok(1));
    assert_eq!(
        validate_slice_turn_pure(2, 0),
        Err(SliceBoundsError::TurnOutOfBounds { turn: 2, cap: 1 })
    );
    assert_eq!(
        validate_slice_turn_pure(MAX_SLICE_TURNS, u32::MAX),
        Ok(MAX_SLICE_TURNS)
    );
    assert_eq!(
        validate_slice_turn_pure(MAX_SLICE_TURNS + 1, u32::MAX),
        Err(SliceBoundsError::TurnOutOfBounds {
            turn: MAX_SLICE_TURNS + 1,
            cap: MAX_SLICE_TURNS,
        })
    );

    // Legal action indices fail closed on empty menu and usize::MAX bounds.
    assert_eq!(
        validate_legal_action_index_pure(usize::MAX, 0),
        Err(SliceBoundsError::EmptyLegalActionMenu)
    );
    assert_eq!(
        validate_legal_action_index_pure(usize::MAX, 1),
        Err(SliceBoundsError::LegalActionIndexOutOfBounds {
            index: usize::MAX,
            legal_count: 1,
        })
    );
    assert_eq!(
        validate_legal_action_index_pure(usize::MAX - 1, usize::MAX),
        Ok(usize::MAX - 1)
    );
    assert_eq!(
        validate_legal_action_index_pure(usize::MAX, usize::MAX),
        Err(SliceBoundsError::LegalActionIndexOutOfBounds {
            index: usize::MAX,
            legal_count: usize::MAX,
        })
    );

    // Life clamps are idempotent and deltas saturate cleanly.
    for raw_life in [
        i32::MIN,
        MIN_SLICE_LIFE - 1,
        MIN_SLICE_LIFE,
        0,
        MAX_SLICE_LIFE,
        MAX_SLICE_LIFE + 1,
        i32::MAX,
    ] {
        let clamped = clamp_life_total_pure(raw_life);
        assert!((MIN_SLICE_LIFE..=MAX_SLICE_LIFE).contains(&clamped));
        assert_eq!(clamp_life_total_pure(clamped), clamped);
    }
    assert_eq!(apply_life_delta_clamped_pure(i32::MIN, -1), MIN_SLICE_LIFE);
    assert_eq!(apply_life_delta_clamped_pure(i32::MAX, 1), MAX_SLICE_LIFE);
    assert_eq!(
        apply_life_delta_clamped_pure(MIN_SLICE_LIFE, -1),
        MIN_SLICE_LIFE
    );
    assert_eq!(
        apply_life_delta_clamped_pure(MAX_SLICE_LIFE, 1),
        MAX_SLICE_LIFE
    );

    // Hand size edge cases (0/0, exact cap, over-cap, usize::MAX).
    assert_eq!(clamp_hand_size_pure(0), 0);
    assert_eq!(
        clamp_hand_size_pure(MAX_SLICE_HAND_SIZE),
        MAX_SLICE_HAND_SIZE
    );
    assert_eq!(clamp_hand_size_pure(usize::MAX), MAX_SLICE_HAND_SIZE);
    assert_eq!(validate_hand_size_pure(0, 0), Ok(0));
    assert_eq!(
        validate_hand_size_pure(1, 0),
        Err(SliceBoundsError::HandSizeExceeded {
            hand_size: 1,
            cap: 0
        })
    );
    assert_eq!(
        validate_hand_size_pure(MAX_SLICE_HAND_SIZE, usize::MAX),
        Ok(MAX_SLICE_HAND_SIZE)
    );
    assert_eq!(
        validate_hand_size_pure(MAX_SLICE_HAND_SIZE + 1, usize::MAX),
        Err(SliceBoundsError::HandSizeExceeded {
            hand_size: MAX_SLICE_HAND_SIZE + 1,
            cap: MAX_SLICE_HAND_SIZE,
        })
    );
}

#[test]
fn replay_determinism_player_name_sensitivity_and_ascii_showcase_json() {
    let run_a = run_playable_arena_session(DEFAULT_SLICE_SEED, DEFAULT_PLAYER_NAME).expect("run a");
    let run_b = run_playable_arena_session(DEFAULT_SLICE_SEED, DEFAULT_PLAYER_NAME).expect("run b");
    let run_other_name =
        run_playable_arena_session(DEFAULT_SLICE_SEED, "Dan Heng").expect("other name");
    assert_eq!(run_a, run_b);
    assert_eq!(run_a.session_digest, run_b.session_digest);
    assert_ne!(run_a.session_digest, run_other_name.session_digest);

    let json_a = run_playable_arena_slice_showcase_json().expect("json a");
    let json_b = run_playable_arena_slice_showcase_json().expect("json b");
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);

    let decoded: PlayableArenaSliceReport = serde_json::from_str(&json_a).expect("decode json");
    let direct = run_playable_arena_slice_showcase().expect("direct showcase");
    assert!(direct.all_checks_passed);
    assert_eq!(decoded, direct);
}

#[test]
fn schedule_audit_and_swarm_clarity_conservation_invariants() {
    let spec = build_playable_slice_schedule();
    assert_eq!(spec.systems().count(), 15);
    let report = verify_schedule(&spec).expect("verify spec");
    assert!(report.is_sound);
    assert!(report.concurrent_conflicts.is_empty());
    assert!(report.residual_conflicts.is_empty());

    let probe = verify_schedule(&build_unsynced_slice_hazard_probe()).expect("hazard probe");
    assert!(!probe.is_sound);
    assert!(
        probe
            .residual_conflicts
            .iter()
            .any(|c| c.kind == ConflictKind::ResidualDirtyRead)
    );
    assert!(probe.wave_plan_verified_sound);

    let barrier = run_bevy_wave_execution_check();
    assert!(barrier.barrier_flush_verified);
    assert_eq!(barrier.entities_visible_after_barrier, 1);

    let audit = run_playable_schedule_audit().expect("schedule audit");
    assert!(audit.all_schedules_conflict_free);
    assert!(audit.hazard_detector_verified);

    let swarm = run_swarm_clarity_bridge().expect("swarm clarity");
    assert_eq!(swarm.seeded_tokens, SWARM_TOKEN_COUNT);
    assert!(swarm.arena_audit.conservation_verified);
    assert_eq!(swarm.arena_audit.leaked_bytes, 0);
    assert!(swarm.cpu_overhead_under_5pct);
    assert_eq!(swarm.wcag_profiles.len(), ColorVisionProfile::ALL.len());
    assert!(swarm.all_wcag_profiles_passed);
}
