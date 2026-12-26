//! Consolidated showcase report uniting the 28,000+ card greedy Commander set cover,
//! pairwise `t=2` covering array, ecosystem anchors, and monotonic ratchet gate.

use std::collections::BTreeMap;

use ef_mtg_corpus::{COMMANDER_STARTING_LIFE, COMMANDER_TOTAL_DECK_SIZE, fnv1a_64};
use ef_mtg_full_rules_audit::MIN_REQUIRED_FIXTURES;
use ef_mtg_tournament::all_tournament_formats;
use ef_qa_corpus_extended::SoakAxisKind;
use serde::{Deserialize, Serialize};

use crate::pairwise::generate_pairwise_t2_report;
use crate::ratchet::{
    CommanderCorpusRatchet, CommanderRatchetCheckResult, CommanderRatchetMetrics,
    EXPECTED_FAMILIES_COVERED, EXPECTED_LAYOUTS_COVERED, evaluate_commander_ratchet,
    load_committed_commander_ratchet,
};
use crate::set_cover::{
    PodSummary, SetCoverConfig, UncoveredCardDiagnostic, build_catalog_entries_from_scale,
    build_commander_set_cover,
};

const SAMPLE_POD_LIMIT: usize = 4;

/// Consolidated report emitted by [`run_full_card_commander_corpus_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FullCardCommanderCorpusReport {
    /// Total MTG catalog cards processed from `ef-mtg-catalog-scale`.
    pub total_catalog_cards: usize,
    /// Unique catalog cards covered inside legal 4-player Commander pods.
    pub total_unique_cards_covered: usize,
    /// Unique coverage ratio in basis points (`10_000` = `100.00%`).
    pub unique_coverage_bps: u32,
    /// Total legal 4-player Commander pods generated.
    pub pods_generated: usize,
    /// Total maindeck card slots assigned across all pods.
    pub total_deck_slots_assigned: usize,
    /// Total overlap filler cards inserted to preserve 100-card singleton decks.
    pub overlap_deck_slots: usize,
    /// Total variant/companion cards distributed across pods.
    pub total_companion_slots_assigned: usize,
    /// Maindeck overlap ratio in basis points (`0..=10_000`).
    pub overlap_ratio_bps: u32,
    /// Singleton violations detected by independent legality verification (`0` expected).
    pub singleton_violations: usize,
    /// Color-identity violations detected by independent legality verification (`0` expected).
    pub color_identity_violations: usize,
    /// Deck-size violations detected by independent legality verification (`0` expected).
    pub deck_size_violations: usize,
    /// Pod-seat violations detected by independent legality verification (`0` expected).
    pub pod_seat_violations: usize,
    /// Bounded uncovered card outlier diagnostics (`empty` expected).
    pub uncovered_outliers: Vec<UncoveredCardDiagnostic>,
    /// Distinct official layouts covered (`23` expected).
    pub layouts_covered: usize,
    /// Per-layout covered card counts ordered deterministically.
    pub layout_coverage: BTreeMap<String, usize>,
    /// Distinct mechanic families covered (`12` expected).
    pub families_covered: usize,
    /// Per-family covered card counts ordered deterministically.
    pub family_coverage: BTreeMap<String, usize>,
    /// Covering-array rows generated for pairwise `t=2` interaction coverage.
    pub pairwise_cases_generated: usize,
    /// Distinct cross-factor `t=2` pairs covered (`364` expected).
    pub pairwise_pairs_covered: usize,
    /// Total expected cross-factor `t=2` pairs (`364`).
    pub pairwise_pairs_total: usize,
    /// Pairwise coverage ratio in basis points (`10_000` = `100.00%`).
    pub pairwise_coverage_bps: u32,
    /// First four generated pods summarized for quick inspection.
    pub sample_pods: Vec<PodSummary>,
    /// Canonical Commander starting life total from `ef-mtg-corpus`.
    pub commander_starting_life: i32,
    /// Canonical Commander total deck size from `ef-mtg-corpus`.
    pub commander_deck_size: usize,
    /// Total tournament formats registered in `ef-mtg-tournament`.
    pub tournament_formats_supported: usize,
    /// Minimum required Comprehensive Rules stress fixtures from `ef-mtg-full-rules-audit`.
    pub rules_audit_min_fixtures: usize,
    /// Total cross-subsystem soak axes from `ef-qa-corpus-extended`.
    pub qa_soak_axes_count: usize,
    /// Deterministic FNV-1a digest of the set-cover assignment.
    pub set_cover_digest_hex: String,
    /// Deterministic FNV-1a digest of the pairwise `t=2` covering array.
    pub pairwise_digest_hex: String,
    /// Overall deterministic report digest (excludes wall-clock `elapsed_ms`).
    pub report_digest_hex: String,
    /// Wall-clock duration in milliseconds (`0` on `wasm32`).
    pub elapsed_ms: u64,
    /// Monotonic ratchet thresholds evaluated against this report.
    pub ratchet: CommanderCorpusRatchet,
    /// Ratchet pass/fail status and any fail-closed violations.
    pub ratchet_result: CommanderRatchetCheckResult,
}

/// Runs the full 28,000-card greedy Commander set cover, pairwise `t=2` covering-array
/// generator, independent legality verification, and monotonic ratchet evaluation.
#[must_use]
pub fn run_full_card_commander_corpus_showcase() -> FullCardCommanderCorpusReport {
    let timer = Timer::start();
    let config = SetCoverConfig::default();
    let entries = build_catalog_entries_from_scale(config.target_card_count, config.chunk_size);
    let set_cover = build_commander_set_cover(&entries, &config)
        .unwrap_or_else(|err| panic!("canonical 28k Commander set cover failed: {err}"));
    let pairwise = generate_pairwise_t2_report(set_cover.pods_generated);

    let ratchet = load_committed_commander_ratchet().unwrap_or(CommanderCorpusRatchet {
        schema_version: 1,
        total_unique_cards_covered: config.target_card_count,
        pods_generated: set_cover.pods_generated,
        pairwise_pairs_covered: pairwise.verification.total_pairs,
        layouts_covered: EXPECTED_LAYOUTS_COVERED,
        families_covered: EXPECTED_FAMILIES_COVERED,
        min_unique_coverage_bps: 10_000,
        min_pairwise_coverage_bps: 10_000,
        max_uncovered_outliers: 0,
    });

    let metrics = CommanderRatchetMetrics {
        total_unique_cards_covered: set_cover.total_unique_cards_covered,
        pods_generated: set_cover.pods_generated,
        pairwise_pairs_covered: pairwise.verification.covered_pairs,
        layouts_covered: set_cover.layouts_covered,
        families_covered: set_cover.families_covered,
        unique_coverage_bps: set_cover.unique_coverage_bps,
        pairwise_coverage_bps: pairwise.verification.coverage_bps,
        uncovered_outliers: set_cover.uncovered_outliers.len(),
    };
    let ratchet_result = evaluate_commander_ratchet(&ratchet, &metrics);

    let tournament_formats_supported = all_tournament_formats().len();
    let rules_audit_min_fixtures = MIN_REQUIRED_FIXTURES;
    let qa_soak_axes_count = SoakAxisKind::ALL.len();

    let digest_payload = format!(
        "CAT:{}|UNIQ:{}|UBPS:{}|PODS:{}|OVLP:{}|LAY:{}|FAM:{}|PW:{}/{}|SC:{}|PWD:{}|OK:{}",
        set_cover.total_catalog_cards,
        set_cover.total_unique_cards_covered,
        set_cover.unique_coverage_bps,
        set_cover.pods_generated,
        set_cover.overlap_ratio_bps,
        set_cover.layouts_covered,
        set_cover.families_covered,
        pairwise.verification.covered_pairs,
        pairwise.verification.total_pairs,
        set_cover.set_cover_digest_hex,
        pairwise.pairwise_digest_hex,
        ratchet_result.passed
    );
    let report_digest_hex = format!("{:016x}", fnv1a_64(digest_payload.as_bytes()));

    let sample_pods = set_cover
        .pod_summaries
        .into_iter()
        .take(SAMPLE_POD_LIMIT)
        .collect();

    FullCardCommanderCorpusReport {
        total_catalog_cards: set_cover.total_catalog_cards,
        total_unique_cards_covered: set_cover.total_unique_cards_covered,
        unique_coverage_bps: set_cover.unique_coverage_bps,
        pods_generated: set_cover.pods_generated,
        total_deck_slots_assigned: set_cover.total_deck_slots_assigned,
        overlap_deck_slots: set_cover.overlap_deck_slots,
        total_companion_slots_assigned: set_cover.total_companion_slots_assigned,
        overlap_ratio_bps: set_cover.overlap_ratio_bps,
        singleton_violations: set_cover.legality.singleton_violations,
        color_identity_violations: set_cover.legality.color_identity_violations,
        deck_size_violations: set_cover.legality.deck_size_violations,
        pod_seat_violations: set_cover.legality.pod_seat_violations,
        uncovered_outliers: set_cover.uncovered_outliers,
        layouts_covered: set_cover.layouts_covered,
        layout_coverage: set_cover.layout_coverage,
        families_covered: set_cover.families_covered,
        family_coverage: set_cover.family_coverage,
        pairwise_cases_generated: pairwise.total_cases,
        pairwise_pairs_covered: pairwise.verification.covered_pairs,
        pairwise_pairs_total: pairwise.verification.total_pairs,
        pairwise_coverage_bps: pairwise.verification.coverage_bps,
        sample_pods,
        commander_starting_life: COMMANDER_STARTING_LIFE,
        commander_deck_size: COMMANDER_TOTAL_DECK_SIZE,
        tournament_formats_supported,
        rules_audit_min_fixtures,
        qa_soak_axes_count,
        set_cover_digest_hex: set_cover.set_cover_digest_hex,
        pairwise_digest_hex: pairwise.pairwise_digest_hex,
        report_digest_hex,
        elapsed_ms: timer.elapsed_ms(),
        ratchet,
        ratchet_result,
    }
}

/// Runs [`run_full_card_commander_corpus_showcase`] and returns pretty-printed JSON.
#[must_use]
pub fn run_full_card_commander_corpus_showcase_json() -> String {
    let report = run_full_card_commander_corpus_showcase();
    serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
struct Timer(std::time::Instant);

#[cfg(not(target_arch = "wasm32"))]
impl Timer {
    fn start() -> Self {
        Self(std::time::Instant::now())
    }

    fn elapsed_ms(&self) -> u64 {
        self.0.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    }
}

#[cfg(target_arch = "wasm32")]
struct Timer;

#[cfg(target_arch = "wasm32")]
impl Timer {
    const fn start() -> Self {
        Self
    }

    const fn elapsed_ms(&self) -> u64 {
        0
    }
}
