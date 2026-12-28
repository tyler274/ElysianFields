use ef_commander_permutation_matrix::{
    BPS_SCALE, CoverageBpsError, MAX_PERMUTATION_BUDGET, assert_monotonic_coverage_pure,
    cartesian_product_saturating, clamp_permutation_budget_pure, coverage_bps_checked_pure,
    digest_coverage_and_shards, partition_shards,
};

#[test]
fn coverage_bps_and_permutation_budget_enforce_bounds_fail_closed() {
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
    assert_eq!(coverage_bps_checked_pure(0, 100), Ok(0));
    assert_eq!(coverage_bps_checked_pure(25, 100), Ok(2_500));
    assert_eq!(coverage_bps_checked_pure(100, 100), Ok(BPS_SCALE));
    assert_eq!(assert_monotonic_coverage_pure(2_500, 5_000), Ok(5_000));
    assert_eq!(
        assert_monotonic_coverage_pure(5_000, 4_999),
        Err(CoverageBpsError::CoverageRegression {
            prev_bps: 5_000,
            next_bps: 4_999,
        })
    );

    assert_eq!(cartesian_product_saturating(&[]), 0);
    assert_eq!(cartesian_product_saturating(&[10, 0, 20]), 0);
    assert_eq!(cartesian_product_saturating(&[10, 20, 30]), 6_000);
    assert_eq!(cartesian_product_saturating(&[u64::MAX, 2]), u64::MAX);
    assert_eq!(
        clamp_permutation_budget_pure(u64::MAX, u64::MAX),
        (MAX_PERMUTATION_BUDGET, true)
    );
    assert_eq!(clamp_permutation_budget_pure(500, 1_000), (500, false));
}

#[test]
fn shard_partition_is_disjoint_contiguous_and_conserves_total() {
    assert_eq!(
        partition_shards(100, 0),
        Err(CoverageBpsError::ZeroShardCount)
    );
    let shards = partition_shards(10, 3).expect("valid 3-shard split");
    assert_eq!(shards.len(), 3);
    assert_eq!((shards[0].start, shards[0].end), (0, 4));
    assert_eq!((shards[1].start, shards[1].end), (4, 7));
    assert_eq!((shards[2].start, shards[2].end), (7, 10));
    let total_sum: u64 = shards.iter().map(|s| s.len()).sum();
    assert_eq!(total_sum, 10);
    assert_ne!(digest_coverage_and_shards(10_000, &shards), 0);
}
