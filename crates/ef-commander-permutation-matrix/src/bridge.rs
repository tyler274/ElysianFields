//! Live workspace bridge into `ef-commander-full-corpus` and `ef-xmage-log-oracle`.

use ef_commander_full_corpus::{
    FullCardCommanderCorpusReport, TOTAL_EXPECTED_PAIRS, generate_pairwise_t2_report,
    load_committed_commander_ratchet,
};
use ef_xmage_log_oracle::{
    DivergenceKind, TraceSourceKind, compare_traces,
    fixtures::{
        CARD_FORGE_1V1_LOG, COCKATRICE_1V1_LOG, MTGO_MORT_1V1_LOG, MTGO_MORT_DIVERGENT_LOG,
    },
    parse_card_forge_log, parse_cockatrice_log, parse_mtgo_mort_log,
    run_xmage_log_oracle_showcase_result,
};
use serde::{Deserialize, Serialize};

use crate::axes::OracleEngine;
use crate::error::PermutationMatrixError;

/// Summary of the live bridge into `ef-commander-full-corpus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusBridgeSummary {
    /// Committed total unique cards covered from `formal/commander-corpus-ratchet.json`.
    pub ratchet_unique_cards_covered: usize,
    /// Committed Commander pods generated (`57`).
    pub ratchet_pods_generated: usize,
    /// Pairwise `t=2` covering-array rows generated live by `ef-commander-full-corpus`.
    pub corpus_pairwise_cases: usize,
    /// Pairwise `t=2` distinct cross-factor pairs covered live (`364`).
    pub corpus_pairwise_pairs_covered: usize,
    /// Expected total cross-factor pairs (`364`).
    pub corpus_pairwise_pairs_total: usize,
    /// Coverage ratio in basis points (`10_000` expected).
    pub corpus_pairwise_coverage_bps: u32,
    /// Deterministic FNV-1a digest reported by `ef-commander-full-corpus`.
    pub corpus_pairwise_digest_hex: String,
    /// `true` iff the bridged corpus pairwise array achieved 100% completeness.
    pub complete: bool,
}

/// Summary of the live bridge into `ef-xmage-log-oracle`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct XmageOracleBridgeSummary {
    /// Number of bundled XMage/Forge/MTGO/Cockatrice fixtures parsed cleanly.
    pub fixtures_parsed: usize,
    /// Total normalized trace events extracted.
    pub total_events: usize,
    /// Total XMage assertions verified.
    pub total_assertions: usize,
    /// XMage Java snippets transpiled into `ef-mtg-scenario-dsl`.
    pub xmage_scenarios_transpiled: usize,
    /// `true` iff Card-Forge vs MTGO vs Cockatrice 1v1 parity passed.
    pub cross_log_parity_passed: bool,
    /// `true` iff the deliberate divergent MTGO log triggered first-divergence detection.
    pub divergence_detection_verified: bool,
    /// Human-readable first divergence captured by `ef-xmage-log-oracle`.
    pub sample_first_divergence: Option<String>,
    /// Deterministic FNV-1a digest from `ef-xmage-log-oracle`.
    pub oracle_report_digest_hex: String,
}

/// Converts an `ef-xmage-log-oracle` [`TraceSourceKind`] into an [`OracleEngine`] when applicable.
#[must_use]
pub const fn map_trace_source(source: TraceSourceKind) -> Option<OracleEngine> {
    match source {
        TraceSourceKind::XmageSinglePlayer | TraceSourceKind::XmageMultiPlayer => {
            Some(OracleEngine::Xmage)
        }
        TraceSourceKind::CardForge => Some(OracleEngine::Forge),
        TraceSourceKind::MtgoMort => Some(OracleEngine::Mtgo),
        TraceSourceKind::Cockatrice => Some(OracleEngine::Cockatrice),
        TraceSourceKind::NativeEngine => None,
    }
}

/// Maps an `ef-xmage-log-oracle` [`DivergenceKind`] into a stable snake-case diagnostic slug.
#[must_use]
pub const fn divergence_kind_slug(kind: DivergenceKind) -> &'static str {
    match kind {
        DivergenceKind::LifeTotal => "life_total",
        DivergenceKind::ZoneCount => "zone_count",
        DivergenceKind::PermanentCount => "permanent_count",
        DivergenceKind::CounterCount => "counter_count",
        DivergenceKind::PowerToughness => "power_toughness",
        DivergenceKind::Winner => "winner",
        DivergenceKind::Elimination => "elimination",
    }
}

/// Queries `ef-commander-full-corpus` live to anchor the permutation matrix on the committed
/// 28,000-card ratchet and 364-pair Commander covering array.
pub fn collect_corpus_bridge_summary() -> Result<CorpusBridgeSummary, PermutationMatrixError> {
    let ratchet = load_committed_commander_ratchet().map_err(|err| {
        PermutationMatrixError::InvalidBridgeAnchor {
            source_name: "ef-commander-full-corpus".to_owned(),
            reason: err.to_string(),
        }
    })?;
    let pairwise = generate_pairwise_t2_report(ratchet.pods_generated);
    let complete = pairwise.verification.complete
        && pairwise.verification.covered_pairs == TOTAL_EXPECTED_PAIRS;

    Ok(CorpusBridgeSummary {
        ratchet_unique_cards_covered: ratchet.total_unique_cards_covered,
        ratchet_pods_generated: ratchet.pods_generated,
        corpus_pairwise_cases: pairwise.total_cases,
        corpus_pairwise_pairs_covered: pairwise.verification.covered_pairs,
        corpus_pairwise_pairs_total: pairwise.verification.total_pairs,
        corpus_pairwise_coverage_bps: pairwise.verification.coverage_bps,
        corpus_pairwise_digest_hex: pairwise.pairwise_digest_hex,
        complete,
    })
}

/// Queries `ef-xmage-log-oracle` live to verify bundled XMage/Forge/MTGO/Cockatrice parity and
/// deliberate divergence detection.
pub fn collect_xmage_oracle_bridge_summary()
-> Result<XmageOracleBridgeSummary, PermutationMatrixError> {
    let report = run_xmage_log_oracle_showcase_result().map_err(|err| {
        PermutationMatrixError::InvalidBridgeAnchor {
            source_name: "ef-xmage-log-oracle".to_owned(),
            reason: err.to_string(),
        }
    })?;

    Ok(XmageOracleBridgeSummary {
        fixtures_parsed: report.fixtures_parsed,
        total_events: report.total_events,
        total_assertions: report.total_assertions,
        xmage_scenarios_transpiled: report.xmage_scenarios_transpiled,
        cross_log_parity_passed: report.cross_log_parity_passed,
        divergence_detection_verified: report.divergence_detection_verified,
        sample_first_divergence: report.sample_first_divergence,
        oracle_report_digest_hex: format!("{:016x}", report.report_digest),
    })
}

/// Runs a direct cross-log parity check across Card-Forge, MTGO/MORT, and Cockatrice bundled
/// fixtures plus the deliberate divergent MTGO log using `ef-xmage-log-oracle` parsers.
pub fn verify_bundled_cross_log_parity() -> Result<(bool, Option<String>), PermutationMatrixError> {
    let map_err =
        |err: ef_xmage_log_oracle::XmageOracleError| PermutationMatrixError::InvalidBridgeAnchor {
            source_name: "ef-xmage-log-oracle".to_owned(),
            reason: err.to_string(),
        };
    let forge =
        parse_card_forge_log("perm_forge_1v1", "Forge 1v1", CARD_FORGE_1V1_LOG).map_err(map_err)?;
    let mtgo =
        parse_mtgo_mort_log("perm_mtgo_1v1", "MTGO 1v1", MTGO_MORT_1V1_LOG).map_err(map_err)?;
    let cockatrice =
        parse_cockatrice_log("perm_cockatrice_1v1", "Cockatrice 1v1", COCKATRICE_1V1_LOG)
            .map_err(map_err)?;
    let divergent = parse_mtgo_mort_log("perm_mtgo_div", "MTGO Divergent", MTGO_MORT_DIVERGENT_LOG)
        .map_err(map_err)?;

    let parity_ok = compare_traces(&forge, &mtgo).parity_passed
        && compare_traces(&forge, &cockatrice).parity_passed;
    let first_div = compare_traces(&forge, &divergent)
        .first_divergence
        .map(|d| format!("{}:{}", divergence_kind_slug(d.kind), d.key));

    Ok((parity_ok, first_div))
}

/// Validates a serialized `FullCardCommanderCorpusReport` JSON payload from
/// `ef-commander-full-corpus` against minimum integrity constraints.
pub fn verify_corpus_report_json(raw: &str) -> Result<CorpusBridgeSummary, PermutationMatrixError> {
    let report: FullCardCommanderCorpusReport = serde_json::from_str(raw)?;
    if !report.ratchet_result.passed {
        return Err(PermutationMatrixError::InvalidBridgeAnchor {
            source_name: "ef-commander-full-corpus".to_owned(),
            reason: format!("ratchet failed: {:?}", report.ratchet_result.violations),
        });
    }
    Ok(CorpusBridgeSummary {
        ratchet_unique_cards_covered: report.total_unique_cards_covered,
        ratchet_pods_generated: report.pods_generated,
        corpus_pairwise_cases: report.pairwise_cases_generated,
        corpus_pairwise_pairs_covered: report.pairwise_pairs_covered,
        corpus_pairwise_pairs_total: report.pairwise_pairs_total,
        corpus_pairwise_coverage_bps: report.pairwise_coverage_bps,
        corpus_pairwise_digest_hex: report.pairwise_digest_hex,
        complete: report.pairwise_pairs_total > 0
            && report.pairwise_pairs_covered == report.pairwise_pairs_total
            && report.ratchet_result.passed,
    })
}
