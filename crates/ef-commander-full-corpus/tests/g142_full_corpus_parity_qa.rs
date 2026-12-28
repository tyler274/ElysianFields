//! G142.25 QA regression tests for `ef-commander-full-corpus` covering:
//! - Monotonic ratchet schema validation and fail-closed regression enforcement across
//!   every threshold field.
//! - Pairwise `t=2` covering-array permutation validity, zero-pod clamping, digest format,
//!   and determinism.
//! - Consolidated Commander parity report JSON determinism (no wall-clock drift) and
//!   full 28,000-card showcase invariants.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_commander_full_corpus::{
    BPS_SCALE, CommanderRatchetMetrics, FullCorpusError, MIN_COMMANDER_ARCHETYPES,
    TOTAL_EXPECTED_PAIRS, enforce_commander_ratchet, generate_pairwise_t2_cases,
    load_committed_commander_ratchet, parse_commander_ratchet_json, run_commander_parity_report,
    run_commander_parity_report_json, run_full_card_commander_corpus_showcase,
    verify_pairwise_t2_coverage,
};

fn is_hex_16(s: &str) -> bool {
    s.len() == 16
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[test]
fn ratchet_parser_rejects_malformed_json_and_invalid_thresholds() {
    assert!(matches!(
        parse_commander_ratchet_json("{not valid json"),
        Err(FullCorpusError::Json(_))
    ));

    let valid = load_committed_commander_ratchet().expect("committed ratchet parses");
    let mut bad_cases = Vec::new();

    let mut c = valid.clone();
    c.schema_version = 0;
    bad_cases.push(c);

    let mut c = valid.clone();
    c.total_unique_cards_covered = 0;
    bad_cases.push(c);

    let mut c = valid.clone();
    c.pods_generated = 0;
    bad_cases.push(c);

    let mut c = valid.clone();
    c.layouts_covered = 22;
    bad_cases.push(c);

    let mut c = valid.clone();
    c.families_covered = 11;
    bad_cases.push(c);

    let mut c = valid.clone();
    c.min_unique_coverage_bps = BPS_SCALE + 1;
    bad_cases.push(c);

    let mut c = valid;
    c.min_pairwise_coverage_bps = BPS_SCALE + 1;
    bad_cases.push(c);

    for bad in bad_cases {
        let json = serde_json::to_string(&bad).expect("serialize bad ratchet");
        assert!(matches!(
            parse_commander_ratchet_json(&json),
            Err(FullCorpusError::InvalidRatchet { .. })
        ));
    }
}

#[test]
fn enforce_commander_ratchet_catches_every_single_metric_regression() {
    let ratchet = load_committed_commander_ratchet().expect("committed ratchet parses");
    let baseline = CommanderRatchetMetrics {
        total_unique_cards_covered: ratchet.total_unique_cards_covered,
        pods_generated: ratchet.pods_generated,
        pairwise_pairs_covered: ratchet.pairwise_pairs_covered,
        layouts_covered: ratchet.layouts_covered,
        families_covered: ratchet.families_covered,
        unique_coverage_bps: ratchet.min_unique_coverage_bps,
        pairwise_coverage_bps: ratchet.min_pairwise_coverage_bps,
        uncovered_outliers: ratchet.max_uncovered_outliers,
    };

    assert!(enforce_commander_ratchet(&ratchet, &baseline).is_ok());

    let mut regressed = baseline;
    regressed.total_unique_cards_covered = ratchet.total_unique_cards_covered.saturating_sub(1);
    assert!(matches!(
        enforce_commander_ratchet(&ratchet, &regressed),
        Err(FullCorpusError::RatchetRegression { .. })
    ));

    let mut regressed = baseline;
    regressed.pods_generated = ratchet.pods_generated.saturating_sub(1);
    assert!(matches!(
        enforce_commander_ratchet(&ratchet, &regressed),
        Err(FullCorpusError::RatchetRegression { .. })
    ));

    let mut regressed = baseline;
    regressed.pairwise_pairs_covered = ratchet.pairwise_pairs_covered.saturating_sub(1);
    assert!(matches!(
        enforce_commander_ratchet(&ratchet, &regressed),
        Err(FullCorpusError::RatchetRegression { .. })
    ));

    let mut regressed = baseline;
    regressed.layouts_covered = 22;
    assert!(matches!(
        enforce_commander_ratchet(&ratchet, &regressed),
        Err(FullCorpusError::RatchetRegression { .. })
    ));

    let mut regressed = baseline;
    regressed.families_covered = 11;
    assert!(matches!(
        enforce_commander_ratchet(&ratchet, &regressed),
        Err(FullCorpusError::RatchetRegression { .. })
    ));

    let mut regressed = baseline;
    regressed.unique_coverage_bps = ratchet.min_unique_coverage_bps.saturating_sub(1);
    assert!(matches!(
        enforce_commander_ratchet(&ratchet, &regressed),
        Err(FullCorpusError::RatchetRegression { .. })
    ));

    let mut regressed = baseline;
    regressed.pairwise_coverage_bps = ratchet.min_pairwise_coverage_bps.saturating_sub(1);
    assert!(matches!(
        enforce_commander_ratchet(&ratchet, &regressed),
        Err(FullCorpusError::RatchetRegression { .. })
    ));

    let mut regressed = baseline;
    regressed.uncovered_outliers = ratchet.max_uncovered_outliers.saturating_add(1);
    assert!(matches!(
        enforce_commander_ratchet(&ratchet, &regressed),
        Err(FullCorpusError::RatchetRegression { .. })
    ));
}

#[test]
fn pairwise_t2_cases_have_valid_seat_permutations_and_zero_pod_clamping() {
    let zero_pods = generate_pairwise_t2_cases(0);
    let seven_pods = generate_pairwise_t2_cases(7);
    assert_eq!(zero_pods.len(), seven_pods.len());
    assert!(!zero_pods.is_empty());

    for (idx, row) in zero_pods.iter().enumerate() {
        assert_eq!(row.case_index, idx);
        assert_eq!(row.target_pod_index, 0);
        assert!(is_hex_16(&row.case_seed_hex));
        let seats: BTreeSet<u8> = row.seat_permutation.iter().copied().collect();
        assert_eq!(seats, BTreeSet::from([0, 1, 2, 3]));
    }

    for (idx, row) in seven_pods.iter().enumerate() {
        assert_eq!(row.target_pod_index, idx % 7);
    }

    let ver = verify_pairwise_t2_coverage(&seven_pods);
    assert!(ver.complete);
    assert_eq!(ver.covered_pairs, TOTAL_EXPECTED_PAIRS);
    assert_eq!(ver.total_pairs, TOTAL_EXPECTED_PAIRS);
    assert_eq!(ver.coverage_bps, BPS_SCALE);
    assert!(ver.missing_pairs.is_empty());
}

#[test]
fn parity_report_and_full_corpus_showcase_are_deterministic_and_pass_ratchet() {
    let json_a = run_commander_parity_report_json().expect("parity report json a");
    let json_b = run_commander_parity_report_json().expect("parity report json b");
    assert_eq!(json_a, json_b);

    let parity = run_commander_parity_report().expect("parity report");
    assert!(parity.all_passed);
    assert!(parity.subgames_depth_1_to_4.all_passed);
    assert!(parity.layer_cycles.all_passed);
    assert!(parity.commander_tax.all_passed);
    assert!(parity.archetypes.total_archetypes >= MIN_COMMANDER_ARCHETYPES);
    assert!(is_hex_16(&parity.report_digest_hex));

    let showcase_a = run_full_card_commander_corpus_showcase();
    let showcase_b = run_full_card_commander_corpus_showcase();
    assert!(showcase_a.ratchet_result.passed);
    assert_eq!(showcase_a.unique_coverage_bps, BPS_SCALE);
    assert_eq!(showcase_a.pairwise_coverage_bps, BPS_SCALE);
    assert_eq!(showcase_a.singleton_violations, 0);
    assert_eq!(showcase_a.color_identity_violations, 0);
    assert_eq!(showcase_a.deck_size_violations, 0);
    assert_eq!(showcase_a.pod_seat_violations, 0);
    assert!(showcase_a.uncovered_outliers.is_empty());
    assert!(is_hex_16(&showcase_a.report_digest_hex));
    assert_eq!(showcase_a.report_digest_hex, showcase_b.report_digest_hex);
    assert_eq!(
        showcase_a.set_cover_digest_hex,
        showcase_b.set_cover_digest_hex
    );
    assert_eq!(
        showcase_a.pairwise_digest_hex,
        showcase_b.pairwise_digest_hex
    );
}
