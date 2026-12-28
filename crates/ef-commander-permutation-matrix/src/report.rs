//! Consolidated showcase report for the Commander permutation matrix (`t=2` + targeted `t=3`),
//! live `ef-commander-full-corpus` / `ef-xmage-log-oracle` bridges, and monotonic ratchet gate.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::axes::{MechanicAxis, fnv1a_hex};
use crate::bridge::{
    CorpusBridgeSummary, XmageOracleBridgeSummary, collect_corpus_bridge_summary,
    collect_xmage_oracle_bridge_summary,
};
use crate::error::PermutationMatrixError;
use crate::generator::{
    T2CoverageVerification, T3CoverageVerification, digest_t2_matrix, digest_t3_triples,
    generate_t2_matrix, generate_targeted_t3_triples, validate_pair_case, verify_t2_coverage,
    verify_t3_coverage,
};
use crate::oracle::{
    MatrixOracleParitySummary, run_divergence_detection_self_test, verify_matrix_oracle_parity,
};
use crate::ratchet::{
    PermutationCorpusRatchet, PermutationRatchetCheckResult, PermutationRatchetMetrics,
    evaluate_permutation_ratchet, load_committed_permutation_ratchet,
};

/// Schema version for [`CommanderPermutationMatrixReport`].
pub const REPORT_SCHEMA_VERSION: u32 = 1;

/// Consolidated showcase report emitted by [`run_commander_permutation_matrix_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderPermutationMatrixReport {
    /// Report schema version (`1`).
    pub schema_version: u32,
    /// Distinct mechanics axes covered (`12`).
    pub axes_covered: usize,
    /// Canonical list of all covered axis slugs.
    pub axis_slugs: Vec<String>,
    /// Independent `t=2` coverage verification summary.
    pub t2_verification: T2CoverageVerification,
    /// Independent targeted `t=3` coverage verification summary.
    pub t3_verification: T3CoverageVerification,
    /// Per-axis counts across `t=2` ordered pairs.
    pub t2_per_axis_counts: BTreeMap<String, usize>,
    /// Aggregated XMage/Forge/MTGO differential parity summary.
    pub oracle_parity: MatrixOracleParitySummary,
    /// Diagnostic emitted by the deliberate MTGO divergence self-test.
    pub divergence_self_test_caught: Option<String>,
    /// Live bridge summary from `ef-commander-full-corpus`.
    pub corpus_bridge: CorpusBridgeSummary,
    /// Live bridge summary from `ef-xmage-log-oracle`.
    pub xmage_oracle_bridge: XmageOracleBridgeSummary,
    /// Committed monotonic ratchet thresholds loaded from `formal/permutation-corpus-ratchet.json`.
    pub ratchet: PermutationCorpusRatchet,
    /// Outcome of evaluating this report against `ratchet`.
    pub ratchet_result: PermutationRatchetCheckResult,
    /// Deterministic FNV-1a digest of the `t=2` ordered matrix.
    pub t2_digest_hex: String,
    /// Deterministic FNV-1a digest of the targeted `t=3` suite.
    pub t3_digest_hex: String,
    /// Overall deterministic FNV-1a report digest (bit-exact across runs and `wasm32`).
    pub report_digest_hex: String,
    /// Overall fail-closed pass status (`true` iff all checks, bridges, and ratchet passed).
    pub all_passed: bool,
}

/// Runs the complete Commander permutation matrix showcase, returning a typed error on any
/// invalid ratchet, case invariant violation, or bridge error.
pub fn run_commander_permutation_matrix_showcase_result()
-> Result<CommanderPermutationMatrixReport, PermutationMatrixError> {
    let ratchet = load_committed_permutation_ratchet()?;
    let t2_cases = generate_t2_matrix();
    for case in &t2_cases {
        validate_pair_case(case)?;
    }
    let t3_cases = generate_targeted_t3_triples();

    let t2_verification = verify_t2_coverage(&t2_cases);
    let t3_verification = verify_t3_coverage(&t3_cases);

    let mut t2_per_axis_counts = BTreeMap::new();
    for case in &t2_cases {
        *t2_per_axis_counts
            .entry(case.primary_axis.as_str().to_owned())
            .or_insert(0) += 1;
        *t2_per_axis_counts
            .entry(case.secondary_axis.as_str().to_owned())
            .or_insert(0) += 1;
    }

    let (_, oracle_parity) = verify_matrix_oracle_parity(&t2_cases, &t3_cases);
    let divergence_self_test_caught =
        run_divergence_detection_self_test().map(|d| format!("{:?}:{}", d.kind, d.slot));

    let corpus_bridge = collect_corpus_bridge_summary()?;
    let xmage_oracle_bridge = collect_xmage_oracle_bridge_summary()?;

    let metrics = PermutationRatchetMetrics {
        axes_covered: t2_per_axis_counts.len(),
        unordered_t2_pairs_covered: t2_verification.unordered_pairs_covered,
        ordered_t2_pairs_covered: t2_verification.ordered_pairs_covered,
        targeted_t3_triples_covered: t3_verification.triples_covered,
        politics_submodes_covered: t2_verification.politics_submodes_covered,
        oracle_engines_verified: oracle_parity.engines_verified,
        t2_coverage_bps: t2_verification.ordered_coverage_bps,
        t3_coverage_bps: t3_verification.coverage_bps,
        oracle_parity_bps: oracle_parity.parity_bps,
        unverified_mismatches: oracle_parity.unverified_mismatches,
    };
    let ratchet_result = evaluate_permutation_ratchet(&ratchet, &metrics);

    let t2_digest_hex = digest_t2_matrix(&t2_cases);
    let t3_digest_hex = digest_t3_triples(&t3_cases);
    let digest_payload = format!(
        "V:{REPORT_SCHEMA_VERSION}|T2:{t2_digest_hex}|T3:{t3_digest_hex}|OP:{}|CB:{}|XB:{}|R:{}",
        oracle_parity.parity_digest_hex,
        corpus_bridge.corpus_pairwise_digest_hex,
        xmage_oracle_bridge.oracle_report_digest_hex,
        u8::from(ratchet_result.passed),
    );
    let report_digest_hex = fnv1a_hex(digest_payload.as_bytes());

    let all_passed = t2_verification.complete
        && t3_verification.complete
        && oracle_parity.unverified_mismatches == 0
        && divergence_self_test_caught.is_some()
        && corpus_bridge.complete
        && xmage_oracle_bridge.cross_log_parity_passed
        && xmage_oracle_bridge.divergence_detection_verified
        && ratchet_result.passed;

    Ok(CommanderPermutationMatrixReport {
        schema_version: REPORT_SCHEMA_VERSION,
        axes_covered: MechanicAxis::COUNT,
        axis_slugs: MechanicAxis::ALL
            .iter()
            .map(|a| a.as_str().to_owned())
            .collect(),
        t2_verification,
        t3_verification,
        t2_per_axis_counts,
        oracle_parity,
        divergence_self_test_caught,
        corpus_bridge,
        xmage_oracle_bridge,
        ratchet,
        ratchet_result,
        t2_digest_hex,
        t3_digest_hex,
        report_digest_hex,
        all_passed,
    })
}

/// Runs the complete Commander permutation matrix showcase without panicking.
#[must_use]
pub fn run_commander_permutation_matrix_showcase() -> CommanderPermutationMatrixReport {
    run_commander_permutation_matrix_showcase_result().unwrap_or_else(|err| {
        let fallback_ratchet = PermutationCorpusRatchet {
            schema_version: 1,
            axes_covered: MechanicAxis::COUNT,
            unordered_t2_pairs_covered: 66,
            ordered_t2_pairs_covered: 132,
            targeted_t3_triples_covered: 24,
            politics_submodes_covered: 4,
            oracle_engines_verified: 3,
            min_t2_coverage_bps: 10_000,
            min_t3_coverage_bps: 10_000,
            min_oracle_parity_bps: 10_000,
            max_unverified_mismatches: 0,
        };
        CommanderPermutationMatrixReport {
            schema_version: REPORT_SCHEMA_VERSION,
            axes_covered: 0,
            axis_slugs: Vec::new(),
            t2_verification: T2CoverageVerification {
                unordered_pairs_covered: 0,
                unordered_pairs_total: 66,
                unordered_coverage_bps: 0,
                ordered_pairs_covered: 0,
                ordered_pairs_total: 132,
                ordered_coverage_bps: 0,
                politics_submodes_covered: 0,
                seat_rotations_covered: 0,
                missing_ordered_pairs: Vec::new(),
                complete: false,
            },
            t3_verification: T3CoverageVerification {
                triples_covered: 0,
                triples_expected: 24,
                coverage_bps: 0,
                axes_covered: 0,
                per_axis_counts: BTreeMap::new(),
                per_politics_submode_counts: BTreeMap::new(),
                complete: false,
            },
            t2_per_axis_counts: BTreeMap::new(),
            oracle_parity: MatrixOracleParitySummary {
                total_cases_checked: 0,
                total_oracle_checks: 0,
                matched_oracle_checks: 0,
                unverified_mismatches: 1,
                parity_bps: 0,
                engines_verified: 0,
                per_engine_matches: BTreeMap::new(),
                parity_digest_hex: "0000000000000000".to_owned(),
            },
            divergence_self_test_caught: None,
            corpus_bridge: CorpusBridgeSummary {
                ratchet_unique_cards_covered: 0,
                ratchet_pods_generated: 0,
                corpus_pairwise_cases: 0,
                corpus_pairwise_pairs_covered: 0,
                corpus_pairwise_pairs_total: 0,
                corpus_pairwise_coverage_bps: 0,
                corpus_pairwise_digest_hex: "0000000000000000".to_owned(),
                complete: false,
            },
            xmage_oracle_bridge: XmageOracleBridgeSummary {
                fixtures_parsed: 0,
                total_events: 0,
                total_assertions: 0,
                xmage_scenarios_transpiled: 0,
                cross_log_parity_passed: false,
                divergence_detection_verified: false,
                sample_first_divergence: Some(err.to_string()),
                oracle_report_digest_hex: "0000000000000000".to_owned(),
            },
            ratchet: fallback_ratchet,
            ratchet_result: PermutationRatchetCheckResult {
                passed: false,
                violations: vec![err.to_string()],
            },
            t2_digest_hex: "0000000000000000".to_owned(),
            t3_digest_hex: "0000000000000000".to_owned(),
            report_digest_hex: "0000000000000000".to_owned(),
            all_passed: false,
        }
    })
}

/// Runs the complete showcase and serializes the report as pretty deterministic JSON.
#[must_use]
pub fn run_commander_permutation_matrix_showcase_json() -> String {
    let report = run_commander_permutation_matrix_showcase();
    serde_json::to_string_pretty(&report).unwrap_or_else(|err| {
        serde_json::json!({ "all_passed": false, "error": err.to_string() }).to_string()
    })
}
