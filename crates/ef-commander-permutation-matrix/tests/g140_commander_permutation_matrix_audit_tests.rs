#![forbid(unsafe_code)]

use ef_commander_permutation_matrix::{
    CoverageBpsError, MAX_SHARD_COUNT, PermutationMatrixError, generate_t2_matrix,
    parse_permutation_ratchet_json, partition_shards, validate_pair_case,
    verify_corpus_report_json,
};

#[test]
fn partition_shards_rejects_unbounded_shard_count_without_oom() {
    assert_eq!(
        partition_shards(100, u32::MAX),
        Err(CoverageBpsError::ShardCountExceeded {
            shard_count: u32::MAX,
            max_shards: MAX_SHARD_COUNT,
        })
    );
    assert_eq!(
        partition_shards(100, MAX_SHARD_COUNT + 1),
        Err(CoverageBpsError::ShardCountExceeded {
            shard_count: MAX_SHARD_COUNT + 1,
            max_shards: MAX_SHARD_COUNT,
        })
    );
}

#[test]
fn ratchet_validation_rejects_inconsistent_ordered_vs_unordered_counts() {
    let inverted = serde_json::json!({
        "schema_version": 1,
        "axes_covered": 12,
        "unordered_t2_pairs_covered": 66,
        "ordered_t2_pairs_covered": 65,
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
        parse_permutation_ratchet_json(&inverted),
        Err(PermutationMatrixError::InvalidRatchet { .. })
    ));

    let too_high = serde_json::json!({
        "schema_version": 1,
        "axes_covered": 12,
        "unordered_t2_pairs_covered": 10,
        "ordered_t2_pairs_covered": 21,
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
        parse_permutation_ratchet_json(&too_high),
        Err(PermutationMatrixError::InvalidRatchet { .. })
    ));
}

#[test]
fn validate_pair_case_rejects_mismatched_seat_permutation() {
    let mut case = generate_t2_matrix()[0].clone();
    case.seat_permutation = [3, 2, 1, 0];
    assert!(matches!(
        validate_pair_case(&case),
        Err(PermutationMatrixError::InvalidCase { .. })
    ));
}

#[test]
fn verify_corpus_report_json_does_not_treat_zero_of_zero_as_complete() {
    let mut value: serde_json::Value =
        serde_json::to_value(ef_commander_full_corpus::run_full_card_commander_corpus_showcase())
            .expect("serialize corpus report");
    value["pairwise_pairs_covered"] = serde_json::json!(0);
    value["pairwise_pairs_total"] = serde_json::json!(0);
    value["ratchet_result"]["passed"] = serde_json::json!(true);
    let summary = verify_corpus_report_json(&value.to_string()).expect("parse mutated report");
    assert!(!summary.complete);
}
