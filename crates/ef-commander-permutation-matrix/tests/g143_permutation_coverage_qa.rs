#![forbid(unsafe_code)]

use ef_commander_permutation_matrix::{
    BPS_SCALE, CoverageBpsError, MAX_PERMUTATION_BUDGET, MAX_SHARD_COUNT,
    PermutationRatchetMetrics, assert_monotonic_coverage_pure, cartesian_product_saturating,
    clamp_permutation_budget_pure, compute_shard_range_pure, coverage_bps_checked_pure,
    digest_coverage_and_shards, enforce_permutation_ratchet, load_committed_permutation_ratchet,
    partition_shards, run_commander_permutation_matrix_showcase,
    run_commander_permutation_matrix_showcase_json,
};

#[test]
fn g143_coverage_bps_budget_and_disjoint_shard_partition() {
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
    assert_eq!(coverage_bps_checked_pure(5, 10), Ok(5_000));
    assert_eq!(coverage_bps_checked_pure(10, 10), Ok(BPS_SCALE));

    assert_eq!(
        assert_monotonic_coverage_pure(6_000, 5_999),
        Err(CoverageBpsError::CoverageRegression {
            prev_bps: 6_000,
            next_bps: 5_999,
        })
    );
    assert_eq!(assert_monotonic_coverage_pure(6_000, 6_000), Ok(6_000));

    assert_eq!(cartesian_product_saturating(&[]), 0);
    assert_eq!(cartesian_product_saturating(&[10, 0, 5]), 0);
    assert_eq!(cartesian_product_saturating(&[u64::MAX, 2]), u64::MAX);
    assert_eq!(
        clamp_permutation_budget_pure(MAX_PERMUTATION_BUDGET + 50, u64::MAX),
        (MAX_PERMUTATION_BUDGET, true)
    );
    assert_eq!(clamp_permutation_budget_pure(100, 200), (100, false));

    assert_eq!(
        partition_shards(100, 0),
        Err(CoverageBpsError::ZeroShardCount)
    );
    assert_eq!(
        partition_shards(100, MAX_SHARD_COUNT + 1),
        Err(CoverageBpsError::ShardCountExceeded {
            shard_count: MAX_SHARD_COUNT + 1,
            max_shards: MAX_SHARD_COUNT,
        })
    );
    assert_eq!(
        compute_shard_range_pure(10, 3, 3),
        Err(CoverageBpsError::ShardIndexOutOfBounds {
            shard_index: 3,
            shard_count: 3,
        })
    );

    let shards = partition_shards(10, 3).expect("valid 3 shards");
    assert_eq!(shards.len(), 3);
    assert_eq!(shards[0].start, 0);
    assert_eq!(shards[0].end, shards[1].start);
    assert_eq!(shards[1].end, shards[2].start);
    assert_eq!(shards[2].end, 10);
    assert_eq!(shards.iter().map(|s| s.len()).sum::<u64>(), 10);
    assert_eq!(
        digest_coverage_and_shards(8_000, &shards),
        digest_coverage_and_shards(8_000, &shards)
    );
}

#[test]
fn g143_committed_ratchet_and_showcase_determinism() {
    let ratchet = load_committed_permutation_ratchet().expect("committed ratchet parses");
    let r1 = run_commander_permutation_matrix_showcase();
    let r2 = run_commander_permutation_matrix_showcase();
    assert_eq!(r1.report_digest_hex, r2.report_digest_hex);
    assert!(r1.ratchet_result.passed);
    assert!(r1.all_passed);

    let metrics = PermutationRatchetMetrics {
        axes_covered: r1.t2_per_axis_counts.len(),
        unordered_t2_pairs_covered: r1.t2_verification.unordered_pairs_covered,
        ordered_t2_pairs_covered: r1.t2_verification.ordered_pairs_covered,
        targeted_t3_triples_covered: r1.t3_verification.triples_covered,
        politics_submodes_covered: r1.t2_verification.politics_submodes_covered,
        oracle_engines_verified: r1.oracle_parity.engines_verified,
        t2_coverage_bps: r1.t2_verification.ordered_coverage_bps,
        t3_coverage_bps: r1.t3_verification.coverage_bps,
        oracle_parity_bps: r1.oracle_parity.parity_bps,
        unverified_mismatches: r1.oracle_parity.unverified_mismatches,
    };
    assert!(enforce_permutation_ratchet(&ratchet, &metrics).is_ok());

    let regressed = PermutationRatchetMetrics {
        t2_coverage_bps: metrics.t2_coverage_bps.saturating_sub(1),
        ..metrics
    };
    assert!(enforce_permutation_ratchet(&ratchet, &regressed).is_err());

    let j1 = run_commander_permutation_matrix_showcase_json();
    let j2 = run_commander_permutation_matrix_showcase_json();
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
    assert!(!j1.is_empty());
}
