//! Integration QA contracts for `ef-mtg-corpus-verifier`:
//! rule-family accounting, fail-closed pass-floor gating, 4-seat permutation
//! bijection/hash parity, and deterministic end-to-end corpus verification.

#![forbid(unsafe_code)]

use ef_mtg_corpus_verifier::{
    CorpusFormat, CoverageGateError, CoverageGatePolicy, FULL_COVERAGE_BPS, RuleFamily,
    canonical_four_seat_permutations, compute_coverage_bps, evaluate_coverage_gate, fnv1a_64,
    is_valid_four_seat_bijection, run_corpus_coverage_and_permutation_gate,
    run_cr_corner_case_corpus, run_verification, tally_rule_family_coverage,
    verify_four_seat_permutation_parity,
};

#[test]
fn coverage_bps_accounting_and_pass_floor_gate_fail_closed() {
    assert_eq!(compute_coverage_bps(0, 0), 0);
    assert_eq!(compute_coverage_bps(0, 5), 0);
    assert_eq!(compute_coverage_bps(5, 0), 0);
    assert_eq!(compute_coverage_bps(5, 5), FULL_COVERAGE_BPS);
    assert_eq!(compute_coverage_bps(99, 5), FULL_COVERAGE_BPS);
    assert_eq!(compute_coverage_bps(4, 5), 8_000);
    assert_eq!(compute_coverage_bps(3, 5), 6_000);

    let cr_report = run_cr_corner_case_corpus().expect("cr corner-case corpus must succeed");
    let tally = tally_rule_family_coverage(&cr_report, 1, 0);
    assert_eq!(tally.total_family_count, RuleFamily::ALL.len() as u32);
    assert_eq!(tally.covered_family_count, tally.total_family_count);
    assert_eq!(tally.coverage_bps, FULL_COVERAGE_BPS);
    assert_eq!(tally.unresolved_violations, 0);
    assert!(evaluate_coverage_gate(&tally, CoverageGatePolicy::default()).is_ok());

    let clamped_policy = CoverageGatePolicy {
        min_coverage_bps: u16::MAX,
        min_scenarios_per_family: 1,
    };
    assert!(evaluate_coverage_gate(&tally, clamped_policy).is_ok());

    let with_violations = tally_rule_family_coverage(&cr_report, 1, 2);
    assert!(matches!(
        evaluate_coverage_gate(&with_violations, CoverageGatePolicy::default()),
        Err(CoverageGateError::UnresolvedViolations { count: 2 })
    ));

    let mut under_covered = tally.clone();
    under_covered
        .covered_families
        .remove(&RuleFamily::Cr702Combat);
    under_covered.covered_family_count = under_covered.covered_families.len() as u32;
    under_covered.coverage_bps = compute_coverage_bps(
        under_covered.covered_family_count,
        under_covered.total_family_count,
    );
    assert_eq!(under_covered.coverage_bps, 8_000);
    assert!(matches!(
        evaluate_coverage_gate(&under_covered, CoverageGatePolicy::default()),
        Err(CoverageGateError::CoverageBelowThreshold {
            actual_bps: 8_000,
            required_bps: FULL_COVERAGE_BPS,
        })
    ));

    let floor_80 = CoverageGatePolicy {
        min_coverage_bps: 8_000,
        min_scenarios_per_family: 1,
    };
    assert!(evaluate_coverage_gate(&under_covered, floor_80).is_ok());

    let mut inconsistent = tally.clone();
    inconsistent
        .covered_families
        .remove(&RuleFamily::Cr613Layers);
    assert!(matches!(
        evaluate_coverage_gate(&inconsistent, CoverageGatePolicy::default()),
        Err(CoverageGateError::MissingRuleFamily {
            family: "cr613_layers"
        })
    ));

    let impossible_threshold = tally_rule_family_coverage(&cr_report, u32::MAX, 0);
    assert_eq!(impossible_threshold.covered_family_count, 0);
    assert_eq!(impossible_threshold.coverage_bps, 0);
    assert!(matches!(
        evaluate_coverage_gate(&impossible_threshold, CoverageGatePolicy::default()),
        Err(CoverageGateError::CoverageBelowThreshold {
            actual_bps: 0,
            required_bps: FULL_COVERAGE_BPS,
        })
    ));
}

#[test]
fn four_seat_bijection_and_permutation_hash_parity_contracts() {
    let perms = canonical_four_seat_permutations();
    assert_eq!(perms.len(), 24);
    for &perm in &perms {
        assert!(is_valid_four_seat_bijection(perm));
    }

    assert!(!is_valid_four_seat_bijection([0, 1, 2, 2]));
    assert!(!is_valid_four_seat_bijection([0, 1, 2, 4]));
    assert!(!is_valid_four_seat_bijection([3, 3, 3, 3]));

    let tokens = [
        fnv1a_64(b"qa_seat_alpha"),
        fnv1a_64(b"qa_seat_beta"),
        fnv1a_64(b"qa_seat_gamma"),
        fnv1a_64(b"qa_seat_delta"),
    ];
    let parity_a =
        verify_four_seat_permutation_parity(&perms, tokens).expect("all 24 perms must match");
    let mut reversed = perms.clone();
    reversed.reverse();
    let parity_b =
        verify_four_seat_permutation_parity(&reversed, tokens).expect("reversed perms must match");
    assert_eq!(parity_a.permutations_checked, 24);
    assert!(parity_a.all_bijections_valid);
    assert!(parity_a.all_digests_matched);
    assert_eq!(
        parity_a.canonical_bag_digest_hex,
        parity_b.canonical_bag_digest_hex
    );

    assert!(matches!(
        verify_four_seat_permutation_parity(&[[0, 1, 1, 3]], tokens),
        Err(CoverageGateError::InvalidPermutation { perm: [0, 1, 1, 3] })
    ));

    let empty =
        verify_four_seat_permutation_parity(&[], tokens).expect("empty slice stays well-defined");
    assert_eq!(empty.permutations_checked, 0);
    assert_eq!(
        empty.canonical_bag_digest_hex,
        format!("{:016x}", fnv1a_64(&[]))
    );
}

#[test]
fn full_corpus_verification_and_gate_report_are_deterministic() {
    let report_a = run_verification(None);
    let report_b = run_verification(None);
    assert_eq!(report_a, report_b);
    assert!(report_a.all_passed);
    assert_eq!(report_a.failed_fixtures, 0);
    assert_eq!(
        report_a.passed_fixtures + report_a.failed_fixtures,
        report_a.total_fixtures
    );
    assert_eq!(
        report_a.coverage.positive_fixtures_count + report_a.coverage.negative_fixtures_count,
        report_a.total_fixtures
    );
    assert_eq!(
        report_a.coverage.unique_card_count,
        report_a.coverage.unique_cards.len()
    );
    assert_eq!(report_a.coverage.sha256_digest.len(), 64);

    let commander_only = run_verification(Some(CorpusFormat::Commander));
    assert!(commander_only.all_passed);
    assert!(commander_only.total_fixtures > 0);
    assert!(commander_only.total_fixtures < report_a.total_fixtures);

    let gate_a = run_corpus_coverage_and_permutation_gate(CoverageGatePolicy::default())
        .expect("default gate must pass");
    let gate_b = run_corpus_coverage_and_permutation_gate(CoverageGatePolicy::default())
        .expect("repeat gate must pass");
    assert_eq!(gate_a, gate_b);
    assert_eq!(gate_a.gate_digest_hex.len(), 16);
    assert_eq!(gate_a.coverage.coverage_bps, FULL_COVERAGE_BPS);
    assert_eq!(gate_a.permutation_parity.permutations_checked, 24);

    let json = serde_json::to_string(&gate_a).expect("gate report must serialize");
    let decoded: ef_mtg_corpus_verifier::CorpusGateReport =
        serde_json::from_str(&json).expect("gate report must deserialize");
    assert_eq!(decoded, gate_a);
}
