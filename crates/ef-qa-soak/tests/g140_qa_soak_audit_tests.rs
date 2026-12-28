#![forbid(unsafe_code)]

//! Regression tests for G140.501 `ef-qa-soak` audit hardening:
//! fail-closed soak iteration/turn ceilings and overflow-safe accounting.

use ef_qa_soak::{
    CommanderSoakConfig, MAX_COMMANDER_SOAK_GAMES, MAX_ROGUELIKE_SOAK_RUNS, MAX_SOAK_TICKS,
    RoguelikeSoakConfig, SoakBoundsError, check_soak_outcome_conservation_pure, run_commander_soak,
    run_full_soak_suite, run_roguelike_soak, validate_soak_release_gate_pure,
};

#[test]
fn commander_soak_rejects_oversized_games_and_turns_without_hanging() {
    let too_many_games = run_commander_soak(&CommanderSoakConfig {
        games: usize::MAX,
        turns_per_game: 4,
        base_seed: 42,
    });
    assert_eq!(too_many_games.games_completed, 0);
    assert_eq!(too_many_games.invariant_violations.len(), 1);
    assert!(too_many_games.invariant_violations[0].contains(&MAX_COMMANDER_SOAK_GAMES.to_string()));

    let too_many_turns = run_commander_soak(&CommanderSoakConfig {
        games: 1,
        turns_per_game: u32::MAX,
        base_seed: 42,
    });
    assert_eq!(too_many_turns.games_completed, 0);
    assert_eq!(too_many_turns.invariant_violations.len(), 1);
    assert!(too_many_turns.invariant_violations[0].contains(&MAX_SOAK_TICKS.to_string()));
}

#[test]
fn roguelike_soak_rejects_oversized_runs_without_hanging() {
    let report = run_roguelike_soak(&RoguelikeSoakConfig {
        runs: usize::MAX,
        base_seed: 77,
    });
    assert_eq!(report.runs_completed, 0);
    assert_eq!(report.planes_verified, 0);
    assert_eq!(report.invariant_violations.len(), 1);
    assert!(report.invariant_violations[0].contains(&MAX_ROGUELIKE_SOAK_RUNS.to_string()));

    let full = run_full_soak_suite(
        &CommanderSoakConfig {
            games: MAX_COMMANDER_SOAK_GAMES + 1,
            turns_per_game: 1,
            base_seed: 1,
        },
        &RoguelikeSoakConfig {
            runs: MAX_ROGUELIKE_SOAK_RUNS + 1,
            base_seed: 2,
        },
    );
    assert!(full.total_violations >= 2);
}

#[test]
fn conservation_checks_reject_overflow_in_both_additions() {
    assert!(!check_soak_outcome_conservation_pure(
        u64::MAX,
        1,
        0,
        u64::MAX
    ));
    assert!(!check_soak_outcome_conservation_pure(
        1,
        u64::MAX - 1,
        1,
        u64::MAX
    ));
    assert_eq!(
        validate_soak_release_gate_pure(1, u64::MAX - 1, 1, u64::MAX),
        Err(SoakBoundsError::OutcomeConservationMismatch {
            passed: 1,
            failed: u64::MAX - 1,
            crashed: 1,
            total_runs: u64::MAX,
        })
    );
}
