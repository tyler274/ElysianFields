//! G146.61 E2E tests for `ef-qa-soak`.
//!
//! Covers soak duration/game/run caps, outcome conservation overflow checks,
//! release gating on crashes/failures, and deterministic soak digests.

#![forbid(unsafe_code)]

use ef_qa_soak::{
    CommanderSoakConfig, MAX_COMMANDER_SOAK_GAMES, MAX_ROGUELIKE_SOAK_RUNS, MAX_SOAK_TICKS,
    MIN_SOAK_TICKS, RoguelikeSoakConfig, SOAK_BPS_SCALE, SoakBoundsError,
    check_soak_outcome_conservation_pure, clamp_soak_ticks_pure, pass_rate_bps_pure,
    run_commander_soak, run_roguelike_soak, validate_soak_release_gate_pure,
};

#[test]
fn soak_harness_bounds_conservation_and_release_gate_hold() {
    assert_eq!(clamp_soak_ticks_pure(0), MIN_SOAK_TICKS);
    assert_eq!(clamp_soak_ticks_pure(u32::MAX), MAX_SOAK_TICKS);
    assert!(!check_soak_outcome_conservation_pure(
        u64::MAX,
        1,
        0,
        u64::MAX
    ));
    assert_eq!(pass_rate_bps_pure(u64::MAX, u64::MAX), SOAK_BPS_SCALE);
    assert_eq!(
        validate_soak_release_gate_pure(10, 0, 1, 11),
        Err(SoakBoundsError::CrashDetected { crashed: 1 })
    );
    assert!(
        !run_commander_soak(&CommanderSoakConfig {
            games: MAX_COMMANDER_SOAK_GAMES + 1,
            turns_per_game: 1,
            base_seed: 1,
        })
        .invariant_violations
        .is_empty()
    );
    assert!(
        !run_roguelike_soak(&RoguelikeSoakConfig {
            runs: MAX_ROGUELIKE_SOAK_RUNS + 1,
            base_seed: 1,
        })
        .invariant_violations
        .is_empty()
    );

    let cfg = CommanderSoakConfig {
        games: 4,
        turns_per_game: 10,
        base_seed: 7,
    };
    let s1 = run_commander_soak(&cfg);
    let s2 = run_commander_soak(&cfg);
    assert_eq!(s1, s2);
    assert!(s1.invariant_violations.is_empty());
}
