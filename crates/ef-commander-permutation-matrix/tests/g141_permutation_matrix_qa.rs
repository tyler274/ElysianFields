#![forbid(unsafe_code)]

//! G141.53 QA suite for `ef-commander-permutation-matrix`:
//! coverage BPS and shard-partition conservation, Cartesian budget bounds,
//! complete t=2 and targeted t=3 verification, monotonic ratchet enforcement,
//! and deterministic showcase digests.

use ef_commander_permutation_matrix::{
    BPS_SCALE, CoverageBpsError, MAX_PERMUTATION_BUDGET, MAX_SHARD_COUNT, MechanicAxis,
    ORDERED_T2_PAIR_COUNT, PermutationRatchetMetrics, PoliticsSubmode, SeatRotation,
    TARGETED_T3_TRIPLE_COUNT, UNORDERED_T2_PAIR_COUNT, assert_monotonic_coverage_pure,
    cartesian_product_saturating, clamp_permutation_budget_pure, compute_shard_range_pure,
    coverage_bps_checked_pure, digest_coverage_and_shards, digest_t2_matrix, digest_t3_triples,
    enforce_permutation_ratchet, generate_t2_matrix, generate_targeted_t3_triples,
    load_committed_permutation_ratchet, parse_permutation_ratchet_json, partition_shards,
    run_commander_permutation_matrix_showcase, validate_pair_case, verify_t2_coverage,
    verify_t3_coverage,
};

#[test]
fn coverage_bps_budget_and_shard_partition_conservation() {
    assert_eq!(
        coverage_bps_checked_pure(0, 0),
        Err(CoverageBpsError::ZeroTotal)
    );
    assert_eq!(
        coverage_bps_checked_pure(11, 10),
        Err(CoverageBpsError::CoveredExceedsTotal {
            covered: 11,
            total: 10
        })
    );
    assert_eq!(coverage_bps_checked_pure(0, u64::MAX), Ok(0));
    assert_eq!(coverage_bps_checked_pure(u64::MAX, u64::MAX), Ok(BPS_SCALE));
    assert_eq!(coverage_bps_checked_pure(1, 2), Ok(5_000));

    assert_eq!(assert_monotonic_coverage_pure(5_000, 5_000), Ok(5_000));
    assert_eq!(assert_monotonic_coverage_pure(5_000, 7_500), Ok(7_500));
    assert_eq!(
        assert_monotonic_coverage_pure(7_500, 7_499),
        Err(CoverageBpsError::CoverageRegression {
            prev_bps: 7_500,
            next_bps: 7_499
        })
    );

    assert_eq!(cartesian_product_saturating(&[]), 0);
    assert_eq!(cartesian_product_saturating(&[12, 0, 4]), 0);
    assert_eq!(cartesian_product_saturating(&[12, 11, 4]), 528);
    assert_eq!(
        cartesian_product_saturating(&[u64::MAX, u64::MAX]),
        u64::MAX
    );

    assert_eq!(
        clamp_permutation_budget_pure(u64::MAX, u64::MAX),
        (MAX_PERMUTATION_BUDGET, true)
    );
    assert_eq!(clamp_permutation_budget_pure(500, 1_000), (500, false));
    assert_eq!(clamp_permutation_budget_pure(500, 200), (200, true));

    assert_eq!(
        compute_shard_range_pure(100, 0, 0),
        Err(CoverageBpsError::ZeroShardCount)
    );
    assert_eq!(
        compute_shard_range_pure(100, 4, 4),
        Err(CoverageBpsError::ShardIndexOutOfBounds {
            shard_index: 4,
            shard_count: 4
        })
    );
    assert_eq!(
        partition_shards(100, MAX_SHARD_COUNT + 1),
        Err(CoverageBpsError::ShardCountExceeded {
            shard_count: MAX_SHARD_COUNT + 1,
            max_shards: MAX_SHARD_COUNT
        })
    );

    for (total, count) in [(0_u64, 5_u32), (17, 5), (1_000, 7)] {
        let shards = partition_shards(total, count).expect("valid partition");
        assert_eq!(shards.len(), count as usize);
        let mut cursor = 0_u64;
        let mut sum = 0_u64;
        for s in &shards {
            assert_eq!(s.start, cursor);
            cursor = s.end;
            sum += s.len();
        }
        assert_eq!(cursor, total);
        assert_eq!(sum, total);
        assert_eq!(
            digest_coverage_and_shards(BPS_SCALE, &shards),
            digest_coverage_and_shards(BPS_SCALE, &shards)
        );
    }
}

#[test]
fn t2_and_t3_coverage_completeness_and_case_validation() {
    let t2 = generate_t2_matrix();
    assert_eq!(t2.len(), ORDERED_T2_PAIR_COUNT);
    for case in &t2 {
        validate_pair_case(case).expect("generated t2 case must be valid");
    }
    let t2_ver = verify_t2_coverage(&t2);
    assert!(t2_ver.complete);
    assert_eq!(t2_ver.unordered_pairs_covered, UNORDERED_T2_PAIR_COUNT);
    assert_eq!(t2_ver.ordered_pairs_covered, ORDERED_T2_PAIR_COUNT);
    assert_eq!(t2_ver.unordered_coverage_bps, BPS_SCALE);
    assert_eq!(t2_ver.ordered_coverage_bps, BPS_SCALE);
    assert_eq!(t2_ver.politics_submodes_covered, PoliticsSubmode::COUNT);
    assert_eq!(t2_ver.seat_rotations_covered, SeatRotation::ALL.len());
    assert!(t2_ver.missing_ordered_pairs.is_empty());

    // Corrupted pair case with identical axes fails validation.
    let mut bad = t2[0].clone();
    bad.secondary_axis = bad.primary_axis;
    assert!(validate_pair_case(&bad).is_err());

    let t3 = generate_targeted_t3_triples();
    assert_eq!(t3.len(), TARGETED_T3_TRIPLE_COUNT);
    let t3_ver = verify_t3_coverage(&t3);
    assert!(t3_ver.complete);
    assert_eq!(t3_ver.triples_covered, TARGETED_T3_TRIPLE_COUNT);
    assert_eq!(t3_ver.axes_covered, MechanicAxis::COUNT);
    assert_eq!(t3_ver.coverage_bps, BPS_SCALE);

    assert_eq!(digest_t2_matrix(&t2), digest_t2_matrix(&t2));
    assert_eq!(digest_t3_triples(&t3), digest_t3_triples(&t3));
}

#[test]
fn ratchet_enforcement_and_showcase_determinism() {
    let ratchet = load_committed_permutation_ratchet().expect("committed ratchet loads");
    assert!(parse_permutation_ratchet_json("{}").is_err());

    let good = PermutationRatchetMetrics {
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
    assert!(enforce_permutation_ratchet(&ratchet, &good).is_ok());

    for regressed in [
        PermutationRatchetMetrics {
            axes_covered: ratchet.axes_covered - 1,
            ..good
        },
        PermutationRatchetMetrics {
            ordered_t2_pairs_covered: ratchet.ordered_t2_pairs_covered - 1,
            ..good
        },
        PermutationRatchetMetrics {
            targeted_t3_triples_covered: ratchet.targeted_t3_triples_covered - 1,
            ..good
        },
        PermutationRatchetMetrics {
            oracle_parity_bps: ratchet.min_oracle_parity_bps - 1,
            ..good
        },
        PermutationRatchetMetrics {
            unverified_mismatches: ratchet.max_unverified_mismatches + 1,
            ..good
        },
    ] {
        assert!(enforce_permutation_ratchet(&ratchet, &regressed).is_err());
    }

    let s1 = run_commander_permutation_matrix_showcase();
    let s2 = run_commander_permutation_matrix_showcase();
    assert_eq!(s1, s2);
    assert!(s1.all_passed);
    assert!(s1.ratchet_result.passed);
    assert_eq!(s1.report_digest_hex, s2.report_digest_hex);
}
