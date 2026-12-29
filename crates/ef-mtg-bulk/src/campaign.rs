//! Chunked offline bulk MTGJSON campaign runner, coverage ratchet verifier, and worklist merger.

use std::time::Instant;

use ef_mtg_importer::{
    NormalizedSetImport, SetImportReport, SwarmWorklist, SynthesizedCardRule, build_swarm_worklist,
    synthesize_set_rules,
};
use serde::{Deserialize, Serialize};

use crate::bulk_catalog_index_and_chunk_bounds::clamp_bulk_chunk_size_pure;

/// Maximum balanced swarm lanes allocated by [`run_bulk_atomic_campaign`]
/// to prevent unbounded allocations when passing `lane_count` to the worklist builder.
pub const MAX_BULK_SWARM_LANES: usize = 256;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

#[derive(Debug, Clone, Copy)]
struct Fnv1a64(u64);

impl Fnv1a64 {
    const fn new() -> Self {
        Self(FNV_OFFSET_BASIS)
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }

    fn write_str(&mut self, value: &str) {
        self.write_u64(value.len() as u64);
        self.write_bytes(value.as_bytes());
    }

    fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    fn write_bool(&mut self, value: bool) {
        self.write_bytes(&[u8::from(value)]);
    }

    const fn finish(self) -> u64 {
        self.0
    }
}

/// Execution configuration for a chunked bulk import campaign.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulkImportConfig {
    /// Maximum number of cards synthesized per bounded chunk (clamped to `>= 1`).
    pub batch_size: usize,
    /// Number of balanced disjoint swarm lanes in the merged worklist (clamped to `>= 1`).
    pub lane_count: usize,
    /// When `true`, optional Comprehensive Rules text is parsed and cited for unresolved clauses.
    pub cr_rules_enabled: bool,
}

impl Default for BulkImportConfig {
    fn default() -> Self {
        Self {
            batch_size: 64,
            lane_count: 4,
            cr_rules_enabled: false,
        }
    }
}

/// Monotonic coverage ratchet thresholds enforced fail-closed at the end of a campaign.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverageRatchetBaseline {
    /// Minimum allowed average per-card clause coverage percentage (`0.0..=100.0`).
    pub min_avg_ir_coverage_pct: f32,
    /// Minimum allowed percentage of cards reaching [`ef_mtg_importer::SynthesisTier::AutoComplete`].
    pub min_auto_synthesis_pct: f32,
    /// Maximum allowed percentage of cards remaining in [`ef_mtg_importer::SynthesisTier::ManualSwarmRequired`].
    pub max_manual_swarm_pct: f32,
}

impl Default for CoverageRatchetBaseline {
    fn default() -> Self {
        Self {
            min_avg_ir_coverage_pct: 0.0,
            min_auto_synthesis_pct: 0.0,
            max_manual_swarm_pct: 100.0,
        }
    }
}

/// Progress and tier summary captured for a single bounded synthesis chunk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchProgress {
    /// Zero-based sequential chunk index.
    pub batch_index: usize,
    /// Number of cards processed inside this chunk.
    pub cards_in_batch: usize,
    /// Cards in this chunk classified as [`ef_mtg_importer::SynthesisTier::AutoComplete`].
    pub auto_complete: usize,
    /// Cards in this chunk classified as [`ef_mtg_importer::SynthesisTier::PartialAssist`].
    pub partial_assist: usize,
    /// Cards in this chunk classified as [`ef_mtg_importer::SynthesisTier::ManualSwarmRequired`].
    pub manual_swarm: usize,
    /// Deterministic FNV-1a 64-bit hash returned for this chunk's synthesis report.
    pub batch_hash: u64,
}

/// Aggregate result of a chunked offline bulk MTGJSON `AtomicCards` campaign.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulkSwarmCampaignReport {
    /// Canonical set code from the imported dataset.
    pub set_code: String,
    /// Total number of cards processed across all chunks.
    pub total_cards: usize,
    /// Total number of bounded chunks executed.
    pub batches_processed: usize,
    /// Per-chunk deterministic progress records in execution order.
    pub batches: Vec<BatchProgress>,
    /// Total count of [`ef_mtg_importer::SynthesisTier::AutoComplete`] cards.
    pub auto_complete_count: usize,
    /// Total count of [`ef_mtg_importer::SynthesisTier::PartialAssist`] cards.
    pub partial_assist_count: usize,
    /// Total count of [`ef_mtg_importer::SynthesisTier::ManualSwarmRequired`] cards.
    pub manual_swarm_count: usize,
    /// Mean per-card clause coverage percentage across the entire import (`0.0..=100.0`).
    pub avg_ir_coverage_pct: f32,
    /// Percentage of cards reaching [`ef_mtg_importer::SynthesisTier::AutoComplete`] (`0.0..=100.0`).
    pub auto_synthesis_pct: f32,
    /// `true` only when every threshold in [`CoverageRatchetBaseline`] holds with finite metrics.
    pub ratchet_passed: bool,
    /// Human-readable fail-closed violations explaining why the ratchet failed, if any.
    pub ratchet_violations: Vec<String>,
    /// Deterministic, priority-sorted, balanced disjoint swarm worklist merged across all chunks.
    pub worklist: SwarmWorklist,
    /// Deterministic FNV-1a 64-bit fingerprint independent of wall-clock timing.
    pub campaign_hash: u64,
    /// Wall-clock duration of the campaign in milliseconds (excluded from `campaign_hash`).
    pub elapsed_ms: f64,
}

/// Executes a bounded-chunk bulk synthesis campaign, enforces `baseline` fail-closed,
/// and merges all incomplete cards into a deterministic balanced disjoint [`SwarmWorklist`].
#[must_use]
pub fn run_bulk_atomic_campaign(
    import: &NormalizedSetImport,
    cfg: &BulkImportConfig,
    baseline: &CoverageRatchetBaseline,
    cr_rules_text: Option<&str>,
) -> BulkSwarmCampaignReport {
    let started = Instant::now();
    let batch_size = clamp_bulk_chunk_size_pure(cfg.batch_size);
    let lane_count = cfg.lane_count.clamp(1, MAX_BULK_SWARM_LANES);
    let effective_cr = if cfg.cr_rules_enabled {
        cr_rules_text
    } else {
        None
    };

    let mut batches = Vec::new();
    let mut synthesized_cards: Vec<SynthesizedCardRule> = Vec::with_capacity(import.cards.len());
    let mut auto_complete_count = 0usize;
    let mut partial_assist_count = 0usize;
    let mut manual_swarm_count = 0usize;
    let mut coverage_sum = 0.0_f64;

    for (batch_index, chunk) in import.cards.chunks(batch_size).enumerate() {
        let chunk_import = NormalizedSetImport {
            set_code: import.set_code.clone(),
            set_name: import.set_name.clone(),
            source_format: import.source_format,
            cards: chunk.to_vec(),
        };
        let chunk_report = synthesize_set_rules(&chunk_import, effective_cr);

        auto_complete_count = auto_complete_count.saturating_add(chunk_report.auto_complete_count);
        partial_assist_count =
            partial_assist_count.saturating_add(chunk_report.partial_assist_count);
        manual_swarm_count = manual_swarm_count.saturating_add(chunk_report.manual_swarm_count);
        for card in &chunk_report.cards {
            coverage_sum += f64::from(card.coverage_pct);
        }

        batches.push(BatchProgress {
            batch_index,
            cards_in_batch: chunk_report.total_cards,
            auto_complete: chunk_report.auto_complete_count,
            partial_assist: chunk_report.partial_assist_count,
            manual_swarm: chunk_report.manual_swarm_count,
            batch_hash: chunk_report.import_hash,
        });

        synthesized_cards.extend(chunk_report.cards);
    }

    let total_cards = synthesized_cards.len();
    let batches_processed = batches.len();

    let (avg_ir_coverage_pct, auto_synthesis_pct, manual_swarm_pct) = if total_cards == 0 {
        (100.0_f32, 100.0_f32, 0.0_f32)
    } else {
        let denom = total_cards as f64;
        (
            (coverage_sum / denom) as f32,
            ((auto_complete_count as f64 / denom) * 100.0) as f32,
            ((manual_swarm_count as f64 / denom) * 100.0) as f32,
        )
    };

    let ratchet_violations = evaluate_ratchet(
        baseline,
        avg_ir_coverage_pct,
        auto_synthesis_pct,
        manual_swarm_pct,
    );
    let ratchet_passed = ratchet_violations.is_empty();

    let aggregate_report = SetImportReport {
        set_code: import.set_code.clone(),
        set_name: import.set_name.clone(),
        source_format: import.source_format,
        total_cards,
        auto_complete_count,
        partial_assist_count,
        manual_swarm_count,
        auto_synthesis_pct,
        cards: synthesized_cards,
        import_hash: compute_aggregate_import_hash(&import.set_code, &batches),
    };

    let worklist = build_swarm_worklist(&aggregate_report, lane_count);
    let campaign_hash = compute_campaign_hash(
        &import.set_code,
        total_cards,
        batch_size,
        lane_count,
        cfg.cr_rules_enabled,
        &batches,
        auto_complete_count,
        partial_assist_count,
        manual_swarm_count,
        ratchet_passed,
        &ratchet_violations,
        worklist.worklist_hash,
    );
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;

    BulkSwarmCampaignReport {
        set_code: import.set_code.clone(),
        total_cards,
        batches_processed,
        batches,
        auto_complete_count,
        partial_assist_count,
        manual_swarm_count,
        avg_ir_coverage_pct,
        auto_synthesis_pct,
        ratchet_passed,
        ratchet_violations,
        worklist,
        campaign_hash,
        elapsed_ms,
    }
}

fn evaluate_ratchet(
    baseline: &CoverageRatchetBaseline,
    avg_ir_coverage_pct: f32,
    auto_synthesis_pct: f32,
    manual_swarm_pct: f32,
) -> Vec<String> {
    let mut violations = Vec::new();

    if !baseline.min_avg_ir_coverage_pct.is_finite() || !avg_ir_coverage_pct.is_finite() {
        violations.push("avg_ir_coverage_pct check encountered non-finite metric".to_owned());
    } else if avg_ir_coverage_pct < baseline.min_avg_ir_coverage_pct {
        violations.push(format!(
            "avg_ir_coverage_pct {avg_ir_coverage_pct:.2}% is below baseline {:.2}%",
            baseline.min_avg_ir_coverage_pct
        ));
    }

    if !baseline.min_auto_synthesis_pct.is_finite() || !auto_synthesis_pct.is_finite() {
        violations.push("auto_synthesis_pct check encountered non-finite metric".to_owned());
    } else if auto_synthesis_pct < baseline.min_auto_synthesis_pct {
        violations.push(format!(
            "auto_synthesis_pct {auto_synthesis_pct:.2}% is below baseline {:.2}%",
            baseline.min_auto_synthesis_pct
        ));
    }

    if !baseline.max_manual_swarm_pct.is_finite() || !manual_swarm_pct.is_finite() {
        violations.push("manual_swarm_pct check encountered non-finite metric".to_owned());
    } else if manual_swarm_pct > baseline.max_manual_swarm_pct {
        violations.push(format!(
            "manual_swarm_pct {manual_swarm_pct:.2}% exceeds baseline ceiling {:.2}%",
            baseline.max_manual_swarm_pct
        ));
    }

    violations
}

fn compute_aggregate_import_hash(set_code: &str, batches: &[BatchProgress]) -> u64 {
    let mut hasher = Fnv1a64::new();
    hasher.write_str(set_code);
    hasher.write_usize(batches.len());
    for batch in batches {
        hasher.write_usize(batch.batch_index);
        hasher.write_usize(batch.cards_in_batch);
        hasher.write_u64(batch.batch_hash);
    }
    hasher.finish()
}

#[allow(clippy::too_many_arguments)]
fn compute_campaign_hash(
    set_code: &str,
    total_cards: usize,
    batch_size: usize,
    lane_count: usize,
    cr_rules_enabled: bool,
    batches: &[BatchProgress],
    auto_complete_count: usize,
    partial_assist_count: usize,
    manual_swarm_count: usize,
    ratchet_passed: bool,
    ratchet_violations: &[String],
    worklist_hash: u64,
) -> u64 {
    let mut hasher = Fnv1a64::new();
    hasher.write_str(set_code);
    hasher.write_usize(total_cards);
    hasher.write_usize(batch_size);
    hasher.write_usize(lane_count);
    hasher.write_bool(cr_rules_enabled);
    hasher.write_usize(batches.len());
    for batch in batches {
        hasher.write_usize(batch.batch_index);
        hasher.write_usize(batch.cards_in_batch);
        hasher.write_usize(batch.auto_complete);
        hasher.write_usize(batch.partial_assist);
        hasher.write_usize(batch.manual_swarm);
        hasher.write_u64(batch.batch_hash);
    }
    hasher.write_usize(auto_complete_count);
    hasher.write_usize(partial_assist_count);
    hasher.write_usize(manual_swarm_count);
    hasher.write_bool(ratchet_passed);
    hasher.write_usize(ratchet_violations.len());
    for violation in ratchet_violations {
        hasher.write_str(violation);
    }
    hasher.write_u64(worklist_hash);
    hasher.finish()
}

/// Returns the percentage of cards in `report` that remain in manual swarm tier (`0.0..=100.0`).
#[must_use]
pub fn manual_swarm_pct(report: &BulkSwarmCampaignReport) -> f32 {
    if report.total_cards == 0 {
        0.0
    } else {
        (((report.manual_swarm_count as f64 / report.total_cards as f64) * 100.0) as f32)
            .clamp(0.0, 100.0)
    }
}
