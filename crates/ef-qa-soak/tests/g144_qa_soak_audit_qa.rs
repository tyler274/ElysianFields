#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-qa-soak` covering duration/game/run caps,
//! outcome conservation overflow rejection, and zero-crash release gating.

use ef_qa_soak::{
    CommanderSoakConfig, MAX_COMMANDER_SOAK_GAMES, MAX_ROGUELIKE_SOAK_RUNS, MAX_SOAK_TICKS,
    MIN_SOAK_TICKS, RoguelikeSoakConfig, SOAK_BPS_SCALE, SoakBoundsError,
    check_soak_outcome_conservation_pure, clamp_soak_ticks_pure, pass_rate_bps_pure,
    run_commander_soak, run_roguelike_soak, validate_soak_release_gate_pure,
    validate_soak_ticks_pure,
};

#[test]
fn soak_bounds_and_release_gate_reject_overflow_crashes_and_zero_runs() {
    assert_eq!(clamp_soak_ticks_pure(0), MIN_SOAK_TICKS);
    assert_eq!(clamp_soak_ticks_pure(u32::MAX), MAX_SOAK_TICKS);
    assert_eq!(
        validate_soak_ticks_pure(0),
        Err(SoakBoundsError::ZeroSoakTicks {
            min: MIN_SOAK_TICKS
        })
    );
    assert_eq!(
        validate_soak_ticks_pure(MAX_SOAK_TICKS + 1),
        Err(SoakBoundsError::SoakTicksTooLarge {
            ticks: MAX_SOAK_TICKS + 1,
            max: MAX_SOAK_TICKS,
        })
    );

    assert!(!check_soak_outcome_conservation_pure(
        u64::MAX,
        1,
        0,
        u64::MAX
    ));
    assert_eq!(pass_rate_bps_pure(5, 0), 0);
    assert_eq!(pass_rate_bps_pure(u64::MAX, u64::MAX), SOAK_BPS_SCALE);
    assert_eq!(
        validate_soak_release_gate_pure(0, 0, 0, 0),
        Err(SoakBoundsError::ZeroSoakRuns)
    );
    assert_eq!(
        validate_soak_release_gate_pure(9, 0, 1, 10),
        Err(SoakBoundsError::CrashDetected { crashed: 1 })
    );
    assert_eq!(
        validate_soak_release_gate_pure(9, 1, 0, 10),
        Err(SoakBoundsError::FailuresDetected { failed: 1 })
    );
    let ok = validate_soak_release_gate_pure(10, 0, 0, 10).expect("clean gate");
    assert_eq!(ok.pass_rate_bps, SOAK_BPS_SCALE);
}

#[test]
fn commander_and_roguelike_soaks_reject_configs_exceeding_caps() {
    let cmd_over = run_commander_soak(&CommanderSoakConfig {
        games: MAX_COMMANDER_SOAK_GAMES + 1,
        turns_per_game: 1,
        base_seed: 1,
    });
    assert!(!cmd_over.invariant_violations.is_empty());
    assert_eq!(cmd_over.games_completed, 0);

    let cmd_ticks_over = run_commander_soak(&CommanderSoakConfig {
        games: 1,
        turns_per_game: MAX_SOAK_TICKS + 1,
        base_seed: 1,
    });
    assert!(!cmd_ticks_over.invariant_violations.is_empty());
    assert_eq!(cmd_ticks_over.games_completed, 0);

    let rogue_over = run_roguelike_soak(&RoguelikeSoakConfig {
        runs: MAX_ROGUELIKE_SOAK_RUNS + 1,
        base_seed: 1,
    });
    assert!(!rogue_over.invariant_violations.is_empty());
    assert_eq!(rogue_over.runs_completed, 0);
}
