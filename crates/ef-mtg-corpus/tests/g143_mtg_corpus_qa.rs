#![forbid(unsafe_code)]

//! G143 QA verifying 4-seat permutation bijection/digest uniqueness, deterministic
//! judge-scenario execution, and bounded corpus suite runs.

use ef_mtg_corpus::{
    CorpusRunConfig, DEFAULT_CORPUS_SEED, FOUR_SEAT_PERMUTATION_COUNT, MultiplayerFormat,
    SeatPermutationError, canonical_four_seat_mapping, four_seat_permutation_digest,
    is_valid_four_seat_permutation, run_all_judge_scenarios, run_corpus_suite,
    verify_all_four_seat_permutations,
};

#[test]
fn four_seat_permutations_and_judge_scenarios_are_deterministic_and_bijective() {
    let perm_audit = verify_all_four_seat_permutations();
    assert_eq!(perm_audit.total_checked, FOUR_SEAT_PERMUTATION_COUNT);
    assert_eq!(perm_audit.distinct_digests, FOUR_SEAT_PERMUTATION_COUNT);
    assert!(perm_audit.all_bijective);
    assert!(perm_audit.all_distinct);
    assert_eq!(perm_audit.audit_digest_hex.len(), 16);

    assert!(is_valid_four_seat_permutation([3, 1, 0, 2]));
    assert!(!is_valid_four_seat_permutation([0, 0, 1, 2]));
    assert!(!is_valid_four_seat_permutation([0, 1, 2, 4]));
    assert_eq!(
        canonical_four_seat_mapping([0, 1, 1, 2]),
        Err(SeatPermutationError::DuplicateSeat { seat: 1 })
    );
    assert_eq!(
        four_seat_permutation_digest([0, 1, 2, 9]),
        Err(SeatPermutationError::SeatOutOfBounds { seat: 9 })
    );

    let scenarios_a = run_all_judge_scenarios();
    let scenarios_b = run_all_judge_scenarios();
    assert_eq!(scenarios_a.corpus_hash, scenarios_b.corpus_hash);
    assert_eq!(scenarios_a.scenario_results, scenarios_b.scenario_results);
    assert!(!scenarios_a.scenario_results.is_empty());
    assert!(scenarios_a.invariant_violations.is_empty());
    assert!(scenarios_a.scenario_results.iter().all(|s| s.passed));
}

#[test]
fn bounded_corpus_suite_run_is_deterministic() {
    let cfg = CorpusRunConfig {
        seed: DEFAULT_CORPUS_SEED,
        games_per_format: 2,
        max_turns_per_game: 12,
        formats: vec![MultiplayerFormat::FreeForAllCommander],
    };
    let run_a = run_corpus_suite(&cfg);
    let run_b = run_corpus_suite(&cfg);
    assert_eq!(run_a.corpus_hash, run_b.corpus_hash);
    assert_eq!(run_a.games_played, 2);
    assert_ne!(run_a.corpus_hash, 0);
}
