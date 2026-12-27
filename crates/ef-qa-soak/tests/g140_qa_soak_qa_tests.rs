#![forbid(unsafe_code)]
//! G140 QA integration tests for `ef-qa-soak`.
//!
//! Covers zero-game/zero-run soak boundaries, `ThresholdProtocol(0..=8)` and
//! expedition-mode rotation determinism, tick clamping and `u64`/`u128`
//! outcome conservation bounds, failure-gate priority ordering, and JSON
//! round-trip integrity for soak configs, reports, and error summaries.

use ef_qa_soak::{
    CommanderSoakConfig, DEFAULT_SOAK_TICKS, FullSoakSummary, MAX_SOAK_TICKS, MIN_SOAK_TICKS,
    QA_SOAK_BOUNDS_KANI_HARNESS_COUNT, RoguelikeSoakConfig, SOAK_BPS_SCALE, SoakBoundsError,
    SoakOutcomeAccounting, check_soak_outcome_conservation_pure, clamp_soak_ticks_pure,
    pass_rate_bps_pure, run_commander_soak, run_full_soak_suite, run_roguelike_soak,
    validate_soak_release_gate_pure, validate_soak_ticks_pure,
};

#[test]
fn soak_budget_bounds_conservation_overflow_and_gate_priority() {
    assert_eq!(QA_SOAK_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MIN_SOAK_TICKS, 1);
    assert_eq!(DEFAULT_SOAK_TICKS, 1_000);
    assert_eq!(MAX_SOAK_TICKS, 100_000);
    assert_eq!(SOAK_BPS_SCALE, 10_000);

    // Exact tick clamping and validation edges.
    assert_eq!(clamp_soak_ticks_pure(0), MIN_SOAK_TICKS);
    assert_eq!(clamp_soak_ticks_pure(MIN_SOAK_TICKS), MIN_SOAK_TICKS);
    assert_eq!(clamp_soak_ticks_pure(MAX_SOAK_TICKS), MAX_SOAK_TICKS);
    assert_eq!(clamp_soak_ticks_pure(u32::MAX), MAX_SOAK_TICKS);
    assert_eq!(validate_soak_ticks_pure(MIN_SOAK_TICKS), Ok(MIN_SOAK_TICKS));
    assert_eq!(validate_soak_ticks_pure(MAX_SOAK_TICKS), Ok(MAX_SOAK_TICKS));
    assert_eq!(
        validate_soak_ticks_pure(u32::MAX),
        Err(SoakBoundsError::SoakTicksTooLarge {
            ticks: u32::MAX,
            max: MAX_SOAK_TICKS,
        })
    );

    // Secondary checked_add overflow and exact u64::MAX sum conservation.
    assert!(!check_soak_outcome_conservation_pure(
        0,
        u64::MAX,
        1,
        u64::MAX
    ));
    assert!(check_soak_outcome_conservation_pure(
        u64::MAX,
        0,
        0,
        u64::MAX
    ));

    // u128 widening pass-rate math stays bounded and panic-free at u64::MAX.
    assert_eq!(pass_rate_bps_pure(u64::MAX, u64::MAX), SOAK_BPS_SCALE);
    assert_eq!(pass_rate_bps_pure(1, 3), 3_333);
    assert_eq!(pass_rate_bps_pure(u64::MAX / 2, u64::MAX), 4_999);

    // Gate failure precedence: ZeroSoakRuns > OutcomeConservationMismatch > CrashDetected > FailuresDetected.
    assert_eq!(
        validate_soak_release_gate_pure(0, 1, 1, 0),
        Err(SoakBoundsError::ZeroSoakRuns)
    );
    assert_eq!(
        validate_soak_release_gate_pure(1, 1, 1, 10),
        Err(SoakBoundsError::OutcomeConservationMismatch {
            passed: 1,
            failed: 1,
            crashed: 1,
            total_runs: 10,
        })
    );
    assert_eq!(
        validate_soak_release_gate_pure(7, 2, 1, 10),
        Err(SoakBoundsError::CrashDetected { crashed: 1 })
    );
    assert_eq!(
        validate_soak_release_gate_pure(8, 2, 0, 10),
        Err(SoakBoundsError::FailuresDetected { failed: 2 })
    );

    // JSON round-trip for SoakOutcomeAccounting and SoakBoundsError.
    let acct = validate_soak_release_gate_pure(50, 0, 0, 50).expect("clean accounting");
    let a_json = serde_json::to_string(&acct).expect("encode accounting");
    let a_back: SoakOutcomeAccounting = serde_json::from_str(&a_json).expect("decode accounting");
    assert_eq!(a_back, acct);

    let err = SoakBoundsError::CrashDetected { crashed: 3 };
    let e_json = serde_json::to_string(&err).expect("encode err");
    let e_back: SoakBoundsError = serde_json::from_str(&e_json).expect("decode err");
    assert_eq!(e_back, err);
}

#[test]
fn soak_seed_determinism_zero_batches_and_protocol_rotation() {
    // Zero-game Commander soak completes cleanly and reacts to seed and turns_per_game.
    let zero_cmd_a = run_commander_soak(&CommanderSoakConfig {
        games: 0,
        turns_per_game: 4,
        base_seed: 101,
    });
    let zero_cmd_b = run_commander_soak(&CommanderSoakConfig {
        games: 0,
        turns_per_game: 4,
        base_seed: 101,
    });
    let zero_cmd_turns = run_commander_soak(&CommanderSoakConfig {
        games: 0,
        turns_per_game: 8,
        base_seed: 101,
    });
    assert_eq!(zero_cmd_a, zero_cmd_b);
    assert_eq!(zero_cmd_a.games_completed, 0);
    assert!(zero_cmd_a.invariant_violations.is_empty());
    assert_ne!(zero_cmd_a.determinism_hash, zero_cmd_turns.determinism_hash);

    // Zero-run Roguelike soak still runs global odds/synthesis audits with zero violations.
    let zero_rog_a = run_roguelike_soak(&RoguelikeSoakConfig {
        runs: 0,
        base_seed: 202,
    });
    let zero_rog_b = run_roguelike_soak(&RoguelikeSoakConfig {
        runs: 0,
        base_seed: 203,
    });
    assert_eq!(zero_rog_a.runs_completed, 0);
    assert!(zero_rog_a.invariant_violations.is_empty());
    assert!(zero_rog_b.invariant_violations.is_empty());
    assert_ne!(zero_rog_a.determinism_hash, zero_rog_b.determinism_hash);

    // 9 Roguelike runs cycle all ThresholdProtocol(0..=8) tiers and all 3 expedition modes.
    let full_a = run_full_soak_suite(
        &CommanderSoakConfig {
            games: 3,
            turns_per_game: 4,
            base_seed: 0x1234_5678,
        },
        &RoguelikeSoakConfig {
            runs: 9,
            base_seed: 0x8765_4321,
        },
    );
    let full_b = run_full_soak_suite(
        &CommanderSoakConfig {
            games: 3,
            turns_per_game: 4,
            base_seed: 0x1234_5678,
        },
        &RoguelikeSoakConfig {
            runs: 9,
            base_seed: 0x8765_4321,
        },
    );
    assert_eq!(full_a, full_b);
    assert_eq!(full_a.total_violations, 0);
    assert_eq!(full_a.commander.games_completed, 3);
    assert_eq!(full_a.commander.redaction_checks_passed, 3);
    assert_eq!(full_a.roguelike.runs_completed, 9);
    assert_eq!(full_a.roguelike.planes_verified, 27);
    assert!(full_a.roguelike.star_merges_executed >= 9);
    assert_eq!(full_a.roguelike.save_roundtrips_verified, 9);
    assert_eq!(full_a.staple_cards_checked, 16);
    assert_eq!(full_a.hsr_cards_checked, 37);

    // Commander summary hash reacts to turns_per_game changes.
    let turns_diff = run_commander_soak(&CommanderSoakConfig {
        games: 3,
        turns_per_game: 6,
        base_seed: 0x1234_5678,
    });
    assert!(turns_diff.invariant_violations.is_empty());
    assert_ne!(
        full_a.commander.determinism_hash,
        turns_diff.determinism_hash
    );

    // FullSoakSummary JSON round-trip preserves exact fields and hashes.
    let json = serde_json::to_string(&full_a).expect("encode summary");
    let decoded: FullSoakSummary = serde_json::from_str(&json).expect("decode summary");
    assert_eq!(decoded, full_a);
}
