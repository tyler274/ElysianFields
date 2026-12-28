//! Showcase report generator aggregating XMage transpilation, log parsing, and differential parity.

use ef_mtg_corpus::fnv1a_64;
use ef_qa_corpus_extended::{SoakAxisKind, VERIFIED_GAME_CRATES_COUNT};
use serde::{Deserialize, Serialize};

use crate::diff::{compare_traces, verify_trace_assertions};
use crate::error::XmageOracleError;
use crate::fixtures::{
    CARD_FORGE_1V1_LOG, CARD_FORGE_4P_COMMANDER_LOG, COCKATRICE_1V1_LOG, MTGO_MORT_1V1_LOG,
    MTGO_MORT_DIVERGENT_LOG, XMAGE_1V1_BOLT_COMBAT_TEST, XMAGE_4P_COMMANDER_TEST,
};
use crate::ir::OracleTrace;
use crate::logs::{parse_card_forge_log, parse_cockatrice_log, parse_mtgo_mort_log};
use crate::xmage_dsl::{parse_xmage_java_test, transpile_xmage_to_scenario};

/// Per-fixture parsing, transpilation, and verification summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureParitySummary {
    /// Trace identifier.
    pub trace_id: String,
    /// Source format string.
    pub source_kind: String,
    /// Player count observed.
    pub player_count: usize,
    /// Normalized event count.
    pub event_count: usize,
    /// Assertion count.
    pub assertion_count: usize,
    /// Whether `ef-mtg-scenario-dsl` execution succeeded.
    pub scenario_transpiled: bool,
    /// Deterministic FNV-1a 64-bit trace digest.
    pub digest: u64,
}

/// Top-level showcase report returned by [`run_xmage_log_oracle_showcase`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct XmageLogOracleReport {
    /// Schema version identifier.
    pub schema_version: u32,
    /// Total bundled fixtures parsed cleanly.
    pub fixtures_parsed: usize,
    /// Total normalized events extracted across all fixtures.
    pub total_events: usize,
    /// Total assertions extracted from XMage tests.
    pub total_assertions: usize,
    /// Number of XMage snippets successfully transpiled into `ef-mtg-scenario-dsl`.
    pub xmage_scenarios_transpiled: usize,
    /// Whether Card-Forge vs MTGO vs Cockatrice 1v1 parity check passed.
    pub cross_log_parity_passed: bool,
    /// Whether the deliberate divergent MTGO fixture triggered first-divergence detection.
    pub divergence_detection_verified: bool,
    /// First divergence diagnostic captured from the deliberate mismatch fixture.
    pub sample_first_divergence: Option<String>,
    /// Oracle text compilation coverage percentage from `ef-mtg-oracle` bridge.
    pub oracle_bridge_coverage_pct: f32,
    /// Count of verified game crates imported from `ef-qa-corpus-extended`.
    pub qa_verified_game_crates: usize,
    /// Related QA soak axis label.
    pub qa_soak_axis: String,
    /// Per-fixture summaries.
    pub summaries: Vec<FixtureParitySummary>,
    /// Deterministic FNV-1a digest across the report body.
    pub report_digest: u64,
}

/// Executes the complete offline XMage DSL + multi-log differential oracle showcase.
///
/// # Panics
/// Never panics on valid bundled fixtures; unexpected errors are surfaced cleanly via
/// [`run_xmage_log_oracle_showcase_result`].
#[must_use]
pub fn run_xmage_log_oracle_showcase() -> XmageLogOracleReport {
    run_xmage_log_oracle_showcase_result().unwrap_or_else(|err| XmageLogOracleReport {
        schema_version: 1,
        fixtures_parsed: 0,
        total_events: 0,
        total_assertions: 0,
        xmage_scenarios_transpiled: 0,
        cross_log_parity_passed: false,
        divergence_detection_verified: false,
        sample_first_divergence: Some(err.to_string()),
        oracle_bridge_coverage_pct: 0.0,
        qa_verified_game_crates: VERIFIED_GAME_CRATES_COUNT,
        qa_soak_axis: SoakAxisKind::TournamentMultiFormat.as_str().to_owned(),
        summaries: Vec::new(),
        report_digest: 0,
    })
}

/// Fallible showcase entrypoint returning typed errors if any fixture fails to parse.
///
/// # Errors
/// Returns [`XmageOracleError`] if parsing, transpilation, or digesting fails.
pub fn run_xmage_log_oracle_showcase_result() -> Result<XmageLogOracleReport, XmageOracleError> {
    let xmage_1v1 = parse_xmage_java_test(XMAGE_1V1_BOLT_COMBAT_TEST)?;
    let xmage_4p = parse_xmage_java_test(XMAGE_4P_COMMANDER_TEST)?;
    let forge_1v1 = parse_card_forge_log("forge_1v1", "Forge 1v1 Bolt", CARD_FORGE_1V1_LOG)?;
    let forge_4p = parse_card_forge_log(
        "forge_4p",
        "Forge 4p Commander",
        CARD_FORGE_4P_COMMANDER_LOG,
    )?;
    let mtgo_1v1 = parse_mtgo_mort_log("mtgo_1v1", "MTGO 1v1 Bolt", MTGO_MORT_1V1_LOG)?;
    let cockatrice_1v1 =
        parse_cockatrice_log("cockatrice_1v1", "Cockatrice 1v1 Bolt", COCKATRICE_1V1_LOG)?;
    let mtgo_divergent = parse_mtgo_mort_log(
        "mtgo_divergent",
        "MTGO 1v1 Divergent",
        MTGO_MORT_DIVERGENT_LOG,
    )?;

    // Transpile both XMage tests directly through ef-mtg-scenario-dsl.
    let s1 = transpile_xmage_to_scenario(XMAGE_1V1_BOLT_COMBAT_TEST)?;
    let s2 = transpile_xmage_to_scenario(XMAGE_4P_COMMANDER_TEST)?;
    let _o1 = s1.execute()?;
    let _o2 = s2.execute()?;

    // Verify cross-log parity (MTGO vs Card-Forge life/winner/zone alignment).
    let parity_forge_mtgo = compare_traces(&forge_1v1, &mtgo_1v1);
    let parity_mtgo_cockatrice = compare_traces(&mtgo_1v1, &cockatrice_1v1);
    let cross_log_parity_passed =
        parity_forge_mtgo.parity_passed && parity_mtgo_cockatrice.parity_passed;

    // Verify first-divergence detection on the deliberate mismatch fixture.
    let div_diff = compare_traces(&forge_1v1, &mtgo_divergent);
    let divergence_detection_verified =
        !div_diff.parity_passed && div_diff.first_divergence.is_some();
    let sample_first_divergence = div_diff.first_divergence.map(|d| d.detail);

    // Ensure XMage 1v1 assertions helper runs cleanly.
    let _xmage_assert_check = verify_trace_assertions(&xmage_1v1, &xmage_1v1.simulate_snapshot());

    // Sample ef-mtg-oracle compilation bridge coverage.
    let oracle_metrics = OracleTrace::compile_oracle_coverage(
        "Lightning Bolt deals 3 damage to any target.\nWhenever a creature dies, draw a card.",
    );

    let all_traces = [
        (&xmage_1v1, true),
        (&xmage_4p, true),
        (&forge_1v1, false),
        (&forge_4p, false),
        (&mtgo_1v1, false),
        (&cockatrice_1v1, false),
    ];

    let mut summaries = Vec::with_capacity(all_traces.len());
    let mut total_events = 0usize;
    let mut total_assertions = 0usize;
    let mut digest_buf = Vec::new();

    for (trace, transpiled) in all_traces {
        let digest = trace.canonical_digest()?;
        total_events = total_events.saturating_add(trace.event_count());
        total_assertions = total_assertions.saturating_add(trace.assertion_count());
        digest_buf.extend_from_slice(&digest.to_le_bytes());
        summaries.push(FixtureParitySummary {
            trace_id: trace.id.clone(),
            source_kind: trace.source_kind.as_str().to_owned(),
            player_count: trace.players.len(),
            event_count: trace.event_count(),
            assertion_count: trace.assertion_count(),
            scenario_transpiled: transpiled,
            digest,
        });
    }

    Ok(XmageLogOracleReport {
        schema_version: 1,
        fixtures_parsed: summaries.len(),
        total_events,
        total_assertions,
        xmage_scenarios_transpiled: 2,
        cross_log_parity_passed,
        divergence_detection_verified,
        sample_first_divergence,
        oracle_bridge_coverage_pct: oracle_metrics.coverage_pct,
        qa_verified_game_crates: VERIFIED_GAME_CRATES_COUNT,
        qa_soak_axis: SoakAxisKind::TournamentMultiFormat.as_str().to_owned(),
        summaries,
        report_digest: fnv1a_64(&digest_buf),
    })
}

/// Serializes the showcase report to pretty JSON.
///
/// # Errors
/// Returns [`XmageOracleError::Serialization`] if JSON encoding fails.
pub fn run_xmage_log_oracle_showcase_json() -> Result<String, XmageOracleError> {
    let report = run_xmage_log_oracle_showcase();
    Ok(serde_json::to_string_pretty(&report)?)
}
