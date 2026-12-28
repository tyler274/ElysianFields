#![forbid(unsafe_code)]

use ef_qa_soak::{
    CommanderSoakConfig, DEFAULT_SOAK_TICKS, MAX_COMMANDER_SOAK_GAMES, MAX_ROGUELIKE_SOAK_RUNS,
    MAX_SOAK_TICKS, MIN_SOAK_TICKS, RoguelikeSoakConfig, SOAK_BPS_SCALE, SoakBoundsError,
    check_soak_outcome_conservation_pure, clamp_soak_ticks_pure, pass_rate_bps_pure,
    run_commander_soak, run_full_soak_suite, run_roguelike_soak, validate_soak_release_gate_pure,
    validate_soak_ticks_pure,
};

#[test]
fn soak_tick_bounds_outcome_conservation_and_release_gate_fail_closed() {
    assert_eq!(clamp_soak_ticks_pure(0), MIN_SOAK_TICKS);
    assert_eq!(clamp_soak_ticks_pure(u32::MAX), MAX_SOAK_TICKS);
    assert_eq!(
        clamp_soak_ticks_pure(DEFAULT_SOAK_TICKS),
        DEFAULT_SOAK_TICKS
    );

    assert_eq!(
        validate_soak_ticks_pure(0),
        Err(SoakBoundsError::ZeroSoakTicks {
            min: MIN_SOAK_TICKS,
        })
    );
    assert_eq!(
        validate_soak_ticks_pure(MAX_SOAK_TICKS + 1),
        Err(SoakBoundsError::SoakTicksTooLarge {
            ticks: MAX_SOAK_TICKS + 1,
            max: MAX_SOAK_TICKS,
        })
    );
    assert_eq!(validate_soak_ticks_pure(MAX_SOAK_TICKS), Ok(MAX_SOAK_TICKS));

    assert_eq!(pass_rate_bps_pure(0, 0), 0);
    assert_eq!(pass_rate_bps_pure(50, 0), 0);
    assert_eq!(pass_rate_bps_pure(25, 100), 2_500);
    assert_eq!(pass_rate_bps_pure(120, 100), SOAK_BPS_SCALE);
    assert_eq!(pass_rate_bps_pure(u64::MAX, u64::MAX), SOAK_BPS_SCALE);

    assert_eq!(
        validate_soak_release_gate_pure(0, 0, 0, 0),
        Err(SoakBoundsError::ZeroSoakRuns)
    );
    assert_eq!(
        validate_soak_release_gate_pure(8, 1, 1, 10),
        Err(SoakBoundsError::CrashDetected { crashed: 1 })
    );
    assert_eq!(
        validate_soak_release_gate_pure(9, 1, 0, 10),
        Err(SoakBoundsError::FailuresDetected { failed: 1 })
    );
    assert!(!check_soak_outcome_conservation_pure(5, 3, 1, 10));
    assert!(!check_soak_outcome_conservation_pure(
        u64::MAX,
        u64::MAX,
        0,
        u64::MAX
    ));

    let gate = validate_soak_release_gate_pure(100, 0, 0, 100).expect("clean soak passes gate");
    assert_eq!(gate.passed, 100);
    assert_eq!(gate.failed, 0);
    assert_eq!(gate.crashed, 0);
    assert_eq!(gate.pass_rate_bps, SOAK_BPS_SCALE);
}

#[test]
fn commander_and_roguelike_soak_runs_are_deterministic_and_zero_violation() {
    let cmd_cfg = CommanderSoakConfig {
        games: 2,
        turns_per_game: 6,
        base_seed: 0x50A4_0141,
    };
    let rog_cfg = RoguelikeSoakConfig {
        runs: 2,
        base_seed: 0x50A4_0242,
    };

    let cmd_a = run_commander_soak(&cmd_cfg);
    let cmd_b = run_commander_soak(&cmd_cfg);
    assert_eq!(cmd_a, cmd_b);
    assert_eq!(cmd_a.games_completed, 2);
    assert!(cmd_a.total_turns > 0);
    assert!(cmd_a.total_priority_passes > 0);
    assert!(cmd_a.redaction_checks_passed > 0);
    assert!(cmd_a.invariant_violations.is_empty());

    let rog_a = run_roguelike_soak(&rog_cfg);
    let rog_b = run_roguelike_soak(&rog_cfg);
    assert_eq!(rog_a, rog_b);
    assert_eq!(rog_a.runs_completed, 2);
    assert_eq!(rog_a.planes_verified, 6);
    assert!(rog_a.save_roundtrips_verified >= 2);
    assert!(rog_a.invariant_violations.is_empty());

    // Distinct seed yields a distinct determinism hash.
    let cmd_other = run_commander_soak(&CommanderSoakConfig {
        base_seed: cmd_cfg.base_seed ^ 0xFF,
        ..cmd_cfg
    });
    assert_ne!(cmd_a.determinism_hash, cmd_other.determinism_hash);
}

#[test]
fn full_soak_suite_audits_catalogs_and_rejects_oversized_configs() {
    let summary = run_full_soak_suite(
        &CommanderSoakConfig {
            games: 1,
            turns_per_game: 4,
            base_seed: 11,
        },
        &RoguelikeSoakConfig {
            runs: 1,
            base_seed: 22,
        },
    );
    assert_eq!(summary.total_violations, 0);
    assert_eq!(summary.staple_cards_checked, 16);
    assert_eq!(summary.hsr_cards_checked, 37);

    // Oversized game, turn, and run counts fail closed immediately without panicking.
    let bad_cmd = run_commander_soak(&CommanderSoakConfig {
        games: MAX_COMMANDER_SOAK_GAMES + 1,
        turns_per_game: MAX_SOAK_TICKS + 1,
        base_seed: 7,
    });
    assert_eq!(bad_cmd.games_completed, 0);
    assert_eq!(bad_cmd.invariant_violations.len(), 2);

    let bad_rog = run_roguelike_soak(&RoguelikeSoakConfig {
        runs: MAX_ROGUELIKE_SOAK_RUNS + 1,
        base_seed: 9,
    });
    assert_eq!(bad_rog.runs_completed, 0);
    assert_eq!(bad_rog.invariant_violations.len(), 1);
}
