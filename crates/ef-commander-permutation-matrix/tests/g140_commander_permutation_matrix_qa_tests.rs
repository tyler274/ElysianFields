#![forbid(unsafe_code)]

use ef_commander_permutation_matrix::{
    BPS_SCALE, CommanderPermutationMatrixReport, CoverageBpsError, MAX_PERMUTATION_BUDGET,
    MechanicAxis, ORDERED_T2_PAIR_COUNT, PermutationMatrixError, PermutationRatchetMetrics,
    TARGETED_T3_TRIPLE_COUNT, UNORDERED_T2_PAIR_COUNT, assert_monotonic_coverage_pure,
    cartesian_product_saturating, clamp_permutation_budget_pure, compute_shard_range_pure,
    coverage_bps_checked_pure, digest_coverage_and_shards, digest_t2_matrix, digest_t3_triples,
    enforce_permutation_ratchet, evaluate_permutation_ratchet, generate_t2_matrix,
    generate_targeted_t3_triples, load_committed_permutation_ratchet,
    parse_permutation_ratchet_json, partition_shards, run_commander_permutation_matrix_showcase,
    run_commander_permutation_matrix_showcase_json, validate_pair_case, verify_t2_coverage,
    verify_t3_coverage,
};

#[test]
fn coverage_bounds_shard_conservation_and_budget_clamping() {
    assert_eq!(
        coverage_bps_checked_pure(0, 0),
        Err(CoverageBpsError::ZeroTotal)
    );
    assert_eq!(
        coverage_bps_checked_pure(11, 10),
        Err(CoverageBpsError::CoveredExceedsTotal {
            covered: 11,
            total: 10,
        })
    );
    assert_eq!(coverage_bps_checked_pure(0, u64::MAX), Ok(0));
    assert_eq!(coverage_bps_checked_pure(u64::MAX, u64::MAX), Ok(BPS_SCALE));
    assert_eq!(coverage_bps_checked_pure(1, 3), Ok(3_333));
    assert_eq!(coverage_bps_checked_pure(2, 3), Ok(6_666));

    assert_eq!(assert_monotonic_coverage_pure(5_000, 5_000), Ok(5_000));
    assert_eq!(assert_monotonic_coverage_pure(5_000, 9_999), Ok(9_999));
    assert_eq!(
        assert_monotonic_coverage_pure(5_000, 4_999),
        Err(CoverageBpsError::CoverageRegression {
            prev_bps: 5_000,
            next_bps: 4_999,
        })
    );

    assert_eq!(cartesian_product_saturating(&[]), 0);
    assert_eq!(cartesian_product_saturating(&[12, 0, 4]), 0);
    assert_eq!(cartesian_product_saturating(&[12, 11, 4]), 528);
    assert_eq!(cartesian_product_saturating(&[u64::MAX, 2]), u64::MAX);

    assert_eq!(clamp_permutation_budget_pure(132, 500), (132, false));
    assert_eq!(clamp_permutation_budget_pure(500, 500), (500, false));
    assert_eq!(clamp_permutation_budget_pure(501, 500), (500, true));
    assert_eq!(
        clamp_permutation_budget_pure(u64::MAX, u64::MAX),
        (MAX_PERMUTATION_BUDGET, true)
    );

    assert_eq!(
        partition_shards(100, 0),
        Err(CoverageBpsError::ZeroShardCount)
    );
    assert_eq!(
        compute_shard_range_pure(100, 4, 4),
        Err(CoverageBpsError::ShardIndexOutOfBounds {
            shard_index: 4,
            shard_count: 4,
        })
    );

    let shards = partition_shards(132, 5).expect("5-way partition of 132");
    assert_eq!(shards.len(), 5);
    let mut cursor = 0_u64;
    let mut total = 0_u64;
    for (idx, shard) in shards.iter().enumerate() {
        assert_eq!(shard.shard_index, idx as u32);
        assert_eq!(shard.start, cursor);
        assert!(!shard.is_empty());
        cursor = shard.end;
        total += shard.len();
    }
    assert_eq!(cursor, 132);
    assert_eq!(total, 132);
    assert_eq!(shards[0].len(), 27);
    assert_eq!(shards[1].len(), 27);
    assert_eq!(shards[2].len(), 26);

    let d1 = digest_coverage_and_shards(BPS_SCALE, &shards);
    let d2 = digest_coverage_and_shards(BPS_SCALE, &shards);
    assert_eq!(d1, d2);
    assert_ne!(d1, digest_coverage_and_shards(BPS_SCALE - 1, &shards));
}

#[test]
fn duplicate_and_impossible_combo_rejection_plus_ratchet_fail_closed() {
    let t2 = generate_t2_matrix();
    assert_eq!(t2.len(), ORDERED_T2_PAIR_COUNT);
    for case in &t2 {
        assert!(validate_pair_case(case).is_ok());
    }
    let t2_ver = verify_t2_coverage(&t2);
    assert!(t2_ver.complete);
    assert_eq!(t2_ver.unordered_pairs_covered, UNORDERED_T2_PAIR_COUNT);
    assert_eq!(t2_ver.ordered_pairs_covered, ORDERED_T2_PAIR_COUNT);

    // Self-pair is impossible and must be rejected.
    let mut self_pair = t2[0].clone();
    self_pair.secondary_axis = self_pair.primary_axis;
    assert!(matches!(
        validate_pair_case(&self_pair),
        Err(PermutationMatrixError::InvalidCase { .. })
    ));

    // Unsorted unordered_key must be rejected.
    let mut bad_key = t2[0].clone();
    bad_key.unordered_key.swap(0, 1);
    assert!(matches!(
        validate_pair_case(&bad_key),
        Err(PermutationMatrixError::InvalidCase { .. })
    ));

    // Empty CR citations must be rejected.
    let mut no_cr = t2[0].clone();
    no_cr.cr_citations.clear();
    assert!(matches!(
        validate_pair_case(&no_cr),
        Err(PermutationMatrixError::InvalidCase { .. })
    ));

    // Missing one ordered pair makes verification incomplete.
    let mut missing_one = t2.clone();
    let dropped = missing_one.pop().expect("non-empty t2 matrix");
    let missing_ver = verify_t2_coverage(&missing_one);
    assert!(!missing_ver.complete);
    assert_eq!(missing_ver.ordered_pairs_covered, ORDERED_T2_PAIR_COUNT - 1);
    assert_eq!(
        missing_ver.missing_ordered_pairs,
        vec![[dropped.primary_axis, dropped.secondary_axis]]
    );

    // Duplicating an existing pair must not inflate unique pair count.
    missing_one.push(missing_one[0].clone());
    let dup_ver = verify_t2_coverage(&missing_one);
    assert!(!dup_ver.complete);
    assert_eq!(dup_ver.ordered_pairs_covered, ORDERED_T2_PAIR_COUNT - 1);

    // Targeted t=3 suite rejects duplicate-axis and mismatched-axes triples.
    let t3 = generate_targeted_t3_triples();
    assert_eq!(t3.len(), TARGETED_T3_TRIPLE_COUNT);
    assert!(verify_t3_coverage(&t3).complete);

    let mut bad_t3 = t3.clone();
    bad_t3.pop();
    let mut dup_axis = t3[0].clone();
    dup_axis.execution_order[1] = dup_axis.execution_order[0];
    bad_t3.push(dup_axis);
    let bad_t3_ver = verify_t3_coverage(&bad_t3);
    assert!(!bad_t3_ver.complete);
    assert_eq!(bad_t3_ver.triples_covered, TARGETED_T3_TRIPLE_COUNT - 1);

    let mut mismatched_t3 = t3.clone();
    mismatched_t3.pop();
    let mut mismatch = t3[0].clone();
    mismatch.axes = [
        MechanicAxis::Copy,
        MechanicAxis::Blink,
        MechanicAxis::Phasing,
    ];
    mismatched_t3.push(mismatch);
    let mismatch_ver = verify_t3_coverage(&mismatched_t3);
    assert!(!mismatch_ver.complete);
    assert_eq!(mismatch_ver.triples_covered, TARGETED_T3_TRIPLE_COUNT - 1);

    // Committed ratchet loads cleanly and rejects regressions fail-closed.
    let ratchet = load_committed_permutation_ratchet().expect("committed ratchet");
    let clean_metrics = PermutationRatchetMetrics {
        axes_covered: ratchet.axes_covered,
        unordered_t2_pairs_covered: ratchet.unordered_t2_pairs_covered,
        ordered_t2_pairs_covered: ratchet.ordered_t2_pairs_covered,
        targeted_t3_triples_covered: ratchet.targeted_t3_triples_covered,
        politics_submodes_covered: ratchet.politics_submodes_covered,
        oracle_engines_verified: ratchet.oracle_engines_verified,
        t2_coverage_bps: ratchet.min_t2_coverage_bps,
        t3_coverage_bps: ratchet.min_t3_coverage_bps,
        oracle_parity_bps: ratchet.min_oracle_parity_bps,
        unverified_mismatches: 0,
    };
    assert!(enforce_permutation_ratchet(&ratchet, &clean_metrics).is_ok());

    let regressed = PermutationRatchetMetrics {
        ordered_t2_pairs_covered: ratchet.ordered_t2_pairs_covered - 1,
        unverified_mismatches: 1,
        ..clean_metrics
    };
    let eval = evaluate_permutation_ratchet(&ratchet, &regressed);
    assert!(!eval.passed);
    assert!(eval.violations.len() >= 2);
    assert!(matches!(
        enforce_permutation_ratchet(&ratchet, &regressed),
        Err(PermutationMatrixError::RatchetRegression { .. })
    ));

    let invalid_json = serde_json::json!({
        "schema_version": 0,
        "axes_covered": 12,
        "unordered_t2_pairs_covered": 66,
        "ordered_t2_pairs_covered": 132,
        "targeted_t3_triples_covered": 24,
        "politics_submodes_covered": 4,
        "oracle_engines_verified": 3,
        "min_t2_coverage_bps": 10000,
        "min_t3_coverage_bps": 10000,
        "min_oracle_parity_bps": 10000,
        "max_unverified_mismatches": 0
    })
    .to_string();
    assert!(matches!(
        parse_permutation_ratchet_json(&invalid_json),
        Err(PermutationMatrixError::InvalidRatchet { .. })
    ));
}

#[test]
fn deterministic_matrix_digests_and_showcase_roundtrip() {
    let t2_a = generate_t2_matrix();
    let t2_b = generate_t2_matrix();
    assert_eq!(digest_t2_matrix(&t2_a), digest_t2_matrix(&t2_b));

    let mut t2_swapped = t2_a.clone();
    t2_swapped.swap(0, 1);
    assert_ne!(digest_t2_matrix(&t2_a), digest_t2_matrix(&t2_swapped));

    let mut t2_mutated = t2_a;
    t2_mutated[0].case_seed_hex = "0000000000000000".to_owned();
    assert_ne!(digest_t2_matrix(&t2_b), digest_t2_matrix(&t2_mutated));

    let t3_a = generate_targeted_t3_triples();
    let t3_b = generate_targeted_t3_triples();
    assert_eq!(digest_t3_triples(&t3_a), digest_t3_triples(&t3_b));

    let mut t3_mutated = t3_a;
    t3_mutated[0].case_seed_hex = "0000000000000000".to_owned();
    assert_ne!(digest_t3_triples(&t3_b), digest_t3_triples(&t3_mutated));

    let report_a = run_commander_permutation_matrix_showcase();
    let report_b = run_commander_permutation_matrix_showcase();
    assert_eq!(report_a, report_b);
    assert!(report_a.all_passed);
    assert_eq!(report_a.report_digest_hex.len(), 16);

    let json_a = run_commander_permutation_matrix_showcase_json();
    let json_b = run_commander_permutation_matrix_showcase_json();
    assert_eq!(json_a, json_b);

    let restored: CommanderPermutationMatrixReport =
        serde_json::from_str(&json_a).expect("deserialize permutation report");
    assert_eq!(restored, report_a);
}
