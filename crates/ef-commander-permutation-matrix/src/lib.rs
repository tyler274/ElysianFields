//! Cross-card wild-card interaction permutation matrix (`t=2` complete + targeted `t=3` triples)
//! bridging `ef-commander-full-corpus` and `ef-xmage-log-oracle`, guarded by the monotonic
//! `formal/permutation-corpus-ratchet.json` contract.
//!
//! Pure-Rust, deterministic, `serde`-serializable, `#![forbid(unsafe_code)]`, and `wasm32`-clean.

#![forbid(unsafe_code)]

pub mod axes;
pub mod bridge;
pub mod card_corpus_coverage_and_permutation_bounds;
pub mod error;
pub mod generator;
pub mod oracle;
pub mod ratchet;
pub mod report;

pub use axes::{
    BPS_SCALE, MechanicAxis, OracleEngine, PoliticsSubmode, SeatRotation, fnv1a_64, fnv1a_hex,
    ratio_bps,
};
pub use bridge::{
    CorpusBridgeSummary, XmageOracleBridgeSummary, collect_corpus_bridge_summary,
    collect_xmage_oracle_bridge_summary, divergence_kind_slug, map_trace_source,
    verify_bundled_cross_log_parity, verify_corpus_report_json,
};
pub use card_corpus_coverage_and_permutation_bounds::{
    CoverageBpsError, MAX_PERMUTATION_BUDGET, MAX_SHARD_COUNT, PermutationShardRange,
    assert_monotonic_coverage_pure, cartesian_product_saturating, clamp_permutation_budget_pure,
    compute_shard_range_pure, coverage_bps_checked_pure, digest_coverage_and_shards,
    partition_shards,
};
pub use error::PermutationMatrixError;
pub use generator::{
    InteractionStateExpectation, ORDERED_T2_PAIR_COUNT, PairPermutationCase,
    T2CoverageVerification, T3CoverageVerification, TARGETED_T3_TRIPLE_COUNT,
    TriplePermutationCase, UNORDERED_T2_PAIR_COUNT, digest_t2_matrix, digest_t3_triples,
    generate_t2_matrix, generate_targeted_t3_triples, validate_pair_case, verify_t2_coverage,
    verify_t3_coverage,
};
pub use oracle::{
    CaseParityRecord, MatrixOracleParitySummary, OracleDivergence, OracleDivergenceKind,
    OracleSourceVerdict, compare_state_snapshots, run_divergence_detection_self_test,
    summarize_parity_records, verify_case_against_oracles, verify_matrix_oracle_parity,
};
pub use ratchet::{
    COMMITTED_PERMUTATION_RATCHET_JSON, PermutationCorpusRatchet, PermutationRatchetCheckResult,
    PermutationRatchetMetrics, enforce_permutation_ratchet, evaluate_permutation_ratchet,
    load_committed_permutation_ratchet, parse_permutation_ratchet_json,
};
pub use report::{
    CommanderPermutationMatrixReport, REPORT_SCHEMA_VERSION,
    run_commander_permutation_matrix_showcase, run_commander_permutation_matrix_showcase_json,
    run_commander_permutation_matrix_showcase_result,
};
