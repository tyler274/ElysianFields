//! Integration soak test suite covering 1,000 Commander games and 500 3-plane Roguelike runs.

use ef_qa_soak::{CommanderSoakConfig, RoguelikeSoakConfig, run_full_soak_suite};

#[test]
fn full_qa_soak_suite_passes_zero_violations() {
    let commander_cfg = CommanderSoakConfig {
        games: 1_000,
        turns_per_game: 12,
        base_seed: 0x2026_0519_0001,
    };
    let roguelike_cfg = RoguelikeSoakConfig {
        runs: 500,
        base_seed: 0x2026_0519_0002,
    };

    let summary = run_full_soak_suite(&commander_cfg, &roguelike_cfg);

    assert_eq!(
        summary.total_violations, 0,
        "unexpected violations: commander={:?} roguelike={:?}",
        summary.commander.invariant_violations, summary.roguelike.invariant_violations
    );
    assert_eq!(summary.commander.games_completed, 1_000);
    assert_eq!(summary.commander.redaction_checks_passed, 1_000);
    assert!(summary.commander.total_turns > 0);
    assert!(summary.commander.total_priority_passes > 0);

    assert_eq!(summary.roguelike.runs_completed, 500);
    assert_eq!(summary.roguelike.planes_verified, 1_500);
    assert!(summary.roguelike.star_merges_executed >= 500);
    assert_eq!(summary.roguelike.save_roundtrips_verified, 500);

    assert_eq!(summary.staple_cards_checked, 16);
    assert_eq!(summary.hsr_cards_checked, 37);
}

#[test]
fn soak_determinism_hash_is_repeatable_and_seed_sensitive() {
    let commander_a = CommanderSoakConfig {
        games: 25,
        turns_per_game: 6,
        base_seed: 0xCAFE_BABE_0001,
    };
    let roguelike_a = RoguelikeSoakConfig {
        runs: 18,
        base_seed: 0xCAFE_BABE_0002,
    };

    let first = run_full_soak_suite(&commander_a, &roguelike_a);
    let second = run_full_soak_suite(&commander_a, &roguelike_a);

    assert_eq!(first.total_violations, 0);
    assert_eq!(second.total_violations, 0);
    assert_eq!(
        first.commander.determinism_hash,
        second.commander.determinism_hash
    );
    assert_eq!(
        first.roguelike.determinism_hash,
        second.roguelike.determinism_hash
    );

    let commander_b = CommanderSoakConfig {
        base_seed: 0xDEAD_BEEF_0001,
        ..commander_a
    };
    let roguelike_b = RoguelikeSoakConfig {
        base_seed: 0xDEAD_BEEF_0002,
        ..roguelike_a
    };

    let shifted = run_full_soak_suite(&commander_b, &roguelike_b);

    assert_eq!(shifted.total_violations, 0);
    assert_ne!(
        first.commander.determinism_hash,
        shifted.commander.determinism_hash
    );
    assert_ne!(
        first.roguelike.determinism_hash,
        shifted.roguelike.determinism_hash
    );
}
