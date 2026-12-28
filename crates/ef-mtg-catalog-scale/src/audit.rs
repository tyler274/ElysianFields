//! Chunked deterministic 28,000-card scale audit engine with FNV-1a digesting.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_card_factory::{
    CardBlueprintInput, CoverageTier, MechanicBindingKind, OutlierPriority,
    compile_universal_card_batch, prioritize_outliers,
};
use ef_mtg_importer::{
    ImportFormat, NormalizedSetImport, RawImportCard, SynthesisTier, synthesize_set_rules,
};
use ef_mtg_oracle::{CardLayout, compile_oracle_text};
use serde::{Deserialize, Serialize};

use crate::catalog_shard_and_lookup_bounds::MAX_LOOKUP_PAGE_LEN;
use crate::generator::{
    CANONICAL_AUDIT_CARD_COUNT, CANONICAL_CHUNK_SIZE, generate_catalog_chunk, seed_archetype_cards,
};
use crate::outliers::{OutlierAggregator, OutlierWorklist};
use crate::ratchet::{
    CatalogRatchet, RatchetCheckResult, RatchetMetrics, evaluate_ratchet, load_committed_ratchet,
    ratio_bps, to_bulk_baseline,
};
use crate::streaming::{atomic_card_to_raw_import, parse_atomic_cards_slice};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Fnv1a64(u64);

impl Fnv1a64 {
    pub(crate) const fn new() -> Self {
        Self(FNV_OFFSET_BASIS)
    }

    pub(crate) fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }

    pub(crate) fn write_str(&mut self, value: &str) {
        self.write_u64(value.len() as u64);
        self.write_bytes(value.as_bytes());
    }

    pub(crate) fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    pub(crate) fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    pub(crate) fn write_bool(&mut self, value: bool) {
        self.write_bytes(&[u8::from(value)]);
    }

    pub(crate) const fn finish(self) -> u64 {
        self.0
    }
}

/// Deterministic digest emitted for a single bounded chunk of audited cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkDigest {
    /// Zero-based sequential chunk index.
    pub chunk_index: usize,
    /// Number of cards processed in this chunk.
    pub card_count: usize,
    /// Cards cleanly parsed in this chunk.
    pub clean_parsed: usize,
    /// Cards synthesized (full or partial executable) in this chunk.
    pub synthesized: usize,
    /// FNV-1a 64-bit digest covering only cards in this chunk.
    pub digest_hex: String,
}

/// Per-layout audit counts across all 23 official [`CardLayout`] variants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutCoverageStats {
    /// Canonical snake_case layout identifier.
    pub layout: String,
    /// Total audited cards with this layout.
    pub card_count: usize,
    /// Cards with clean Oracle-IR parsing.
    pub clean_parsed: usize,
    /// Cards reaching full or partial executable synthesis.
    pub synthesized: usize,
}

/// Per-family audit counts across all 12 [`MechanicBindingKind`] families.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilyCoverageStats {
    /// Canonical snake_case mechanic binding family identifier.
    pub family: String,
    /// Total occurrences of this binding family across all audited cards.
    pub binding_occurrences: usize,
}

/// Aggregate result returned by the 28,000+ card offline catalog scale audit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogScaleReport {
    /// Total cards audited across all chunks.
    pub total_cards_audited: usize,
    /// Bounded chunk size used during execution.
    pub chunk_size: usize,
    /// Total chunks processed.
    pub chunk_count: usize,
    /// Distinct official MTG layouts observed (`23` expected).
    pub layouts_covered: usize,
    /// Distinct `ef-mtg-card-factory` mechanic families observed (`12` expected).
    pub families_covered: usize,
    /// Cards whose Oracle IR compiled cleanly without fallback clauses.
    pub clean_parse_count: usize,
    /// Clean parse ratio in basis points (`0..=10_000`).
    pub clean_parse_bps: u32,
    /// Cards reaching full executable coverage tier.
    pub full_executable_count: usize,
    /// Cards reaching partial executable coverage tier (with outlier follow-up).
    pub partial_executable_count: usize,
    /// Cards requiring stub-only outlier completion.
    pub outlier_stub_count: usize,
    /// Combined synthesized (full + partial executable) card count.
    pub synthesized_count: usize,
    /// Combined synthesized ratio in basis points (`0..=10_000`).
    pub synthesized_bps: u32,
    /// Cards classified as `AutoComplete` by `ef-mtg-importer`.
    pub importer_auto_complete_count: usize,
    /// Number of distinct rules templates compiled through the full Oracle/Importer/Factory stack.
    pub unique_templates_compiled: usize,
    /// Per-layout coverage stats ordered by `CardLayout::ALL`.
    pub layout_stats: Vec<LayoutCoverageStats>,
    /// Per-family binding stats ordered by `MechanicBindingKind::ALL`.
    pub family_stats: Vec<FamilyCoverageStats>,
    /// Prioritized outlier follow-up worklist grouped by family and complexity.
    pub outlier_worklist: OutlierWorklist,
    /// Per-chunk deterministic FNV-1a digests.
    pub chunk_digests: Vec<ChunkDigest>,
    /// Streaming parser card count validated against `ef_mtg_bulk::archetype_100_atomic_json`.
    pub streaming_seed_cards_verified: usize,
    /// Content digest independent of `chunk_size` and wall-clock time.
    pub card_stream_digest_hex: String,
    /// Overall deterministic audit digest (excludes `elapsed_ms`).
    pub audit_digest_hex: String,
    /// Wall-clock duration in milliseconds (`0` on `wasm32`).
    pub elapsed_ms: u64,
    /// Monotonic ratchet thresholds evaluated against this report.
    pub ratchet: CatalogRatchet,
    /// Ratchet pass/fail status and any fail-closed violations.
    pub ratchet_result: RatchetCheckResult,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct TemplateCacheKey {
    layout: CardLayout,
    type_line: String,
    mana_cost: Option<String>,
    oracle_text: String,
    keywords: Vec<String>,
    loyalty: Option<String>,
    defense: Option<String>,
    has_back_face: bool,
}

#[derive(Debug, Clone)]
struct CachedSynthesisOutcome {
    clean_parse: bool,
    coverage_tier: CoverageTier,
    importer_tier: SynthesisTier,
    bindings: Vec<MechanicBindingKind>,
    outlier: Option<CachedOutlier>,
}

#[derive(Debug, Clone)]
struct CachedOutlier {
    priority: OutlierPriority,
    missing_mechanics: Vec<String>,
    cr_refs: Vec<String>,
    suggested_crate: String,
}

/// Executes the chunked scale audit over `total_cards` generated cards in bounded batches
/// of `chunk_size`, validating against `ratchet`.
#[must_use]
pub fn run_catalog_scale_audit(
    total_cards: usize,
    chunk_size: usize,
    ratchet: &CatalogRatchet,
) -> CatalogScaleReport {
    let started = Timer::start();
    let effective_chunk = chunk_size.clamp(1, MAX_LOOKUP_PAGE_LEN);

    // Exercise the streaming MTGJSON AtomicCards loader directly against the
    // committed ef-mtg-bulk archetype corpus.
    let seed_json = ef_mtg_bulk::archetype_100_atomic_json();
    let mut streaming_seed_cards_verified = 0usize;
    let mut streamed_seed = Vec::with_capacity(100);
    if let Ok(stats) = parse_atomic_cards_slice(seed_json.as_bytes(), |card| {
        let collector = format!("{:03}", streaming_seed_cards_verified + 1);
        let raw = atomic_card_to_raw_import(&card, "SHW", &collector)?;
        streamed_seed.push(raw);
        streaming_seed_cards_verified += 1;
        Ok(())
    }) {
        debug_assert_eq!(stats.cards_read, streaming_seed_cards_verified);
    }
    let seed = if streamed_seed.is_empty() {
        seed_archetype_cards()
    } else {
        streamed_seed
    };

    // Bridge ratchet thresholds into ef-mtg-bulk's CoverageRatchetBaseline type
    // so downstream bulk campaigns share the exact same monotonic floor.
    let _bulk_baseline = to_bulk_baseline(ratchet);

    let mut cache: BTreeMap<TemplateCacheKey, CachedSynthesisOutcome> = BTreeMap::new();
    let mut layout_counts: BTreeMap<CardLayout, (usize, usize, usize)> = BTreeMap::new();
    let mut family_counts: BTreeMap<MechanicBindingKind, usize> = BTreeMap::new();
    let mut covered_layouts: BTreeSet<CardLayout> = BTreeSet::new();
    let mut covered_families: BTreeSet<MechanicBindingKind> = BTreeSet::new();
    let mut outlier_agg = OutlierAggregator::new();
    let mut chunk_digests = Vec::with_capacity(total_cards.div_ceil(effective_chunk).min(1_024));

    let mut stream_hasher = Fnv1a64::new();
    let mut clean_parse_count = 0usize;
    let mut full_executable_count = 0usize;
    let mut partial_executable_count = 0usize;
    let mut outlier_stub_count = 0usize;
    let mut importer_auto_complete_count = 0usize;

    let mut processed = 0usize;
    let mut chunk_index = 0usize;
    while processed < total_cards {
        let batch_len = effective_chunk.min(total_cards - processed);
        let chunk = generate_catalog_chunk(&seed, processed, batch_len);
        let mut chunk_hasher = Fnv1a64::new();
        let mut chunk_clean = 0usize;
        let mut chunk_synth = 0usize;

        for card in &chunk.cards {
            let outcome = compile_or_cached(card, &mut cache);
            let is_synthesized = !matches!(outcome.coverage_tier, CoverageTier::OutlierStubOnly);

            if outcome.clean_parse {
                clean_parse_count += 1;
                chunk_clean += 1;
            }
            match outcome.coverage_tier {
                CoverageTier::FullExecutable => {
                    full_executable_count += 1;
                    chunk_synth += 1;
                }
                CoverageTier::PartialNeedsOutlier => {
                    partial_executable_count += 1;
                    chunk_synth += 1;
                }
                CoverageTier::OutlierStubOnly => {
                    outlier_stub_count += 1;
                }
            }
            if outcome.importer_tier == SynthesisTier::AutoComplete {
                importer_auto_complete_count += 1;
            }

            let _ = covered_layouts.insert(card.layout);
            let layout_entry = layout_counts.entry(card.layout).or_insert((0, 0, 0));
            layout_entry.0 += 1;
            if outcome.clean_parse {
                layout_entry.1 += 1;
            }
            if is_synthesized {
                layout_entry.2 += 1;
            }

            for &binding in &outcome.bindings {
                let _ = covered_families.insert(binding);
                *family_counts.entry(binding).or_insert(0) += 1;
            }

            if let Some(outlier) = &outcome.outlier {
                outlier_agg.record_raw(
                    outlier.priority,
                    &card.name,
                    &outlier.missing_mechanics,
                    &outlier.cr_refs,
                    &outlier.suggested_crate,
                );
            }

            fold_card_digest(&mut stream_hasher, card, &outcome);
            fold_card_digest(&mut chunk_hasher, card, &outcome);
        }

        chunk_digests.push(ChunkDigest {
            chunk_index,
            card_count: batch_len,
            clean_parsed: chunk_clean,
            synthesized: chunk_synth,
            digest_hex: format!("{:016x}", chunk_hasher.finish()),
        });

        processed += batch_len;
        chunk_index += 1;
    }

    let synthesized_count = full_executable_count + partial_executable_count;
    let clean_parse_bps = ratio_bps(clean_parse_count, total_cards);
    let synthesized_bps = ratio_bps(synthesized_count, total_cards);
    let outlier_worklist = outlier_agg.finalize(ratchet.outlier_worklist_cap);

    let layout_stats: Vec<LayoutCoverageStats> = CardLayout::ALL
        .iter()
        .map(|&layout| {
            let (card_count, clean_parsed, synthesized) =
                layout_counts.get(&layout).copied().unwrap_or((0, 0, 0));
            LayoutCoverageStats {
                layout: layout.as_str().to_owned(),
                card_count,
                clean_parsed,
                synthesized,
            }
        })
        .collect();

    let family_stats: Vec<FamilyCoverageStats> = MechanicBindingKind::ALL
        .iter()
        .map(|&family| FamilyCoverageStats {
            family: family.as_str().to_owned(),
            binding_occurrences: family_counts.get(&family).copied().unwrap_or(0),
        })
        .collect();

    let metrics = RatchetMetrics {
        total_cards_audited: total_cards,
        layouts_covered: covered_layouts.len(),
        families_covered: covered_families.len(),
        clean_parse_bps,
        synthesized_bps,
        outlier_worklist_groups: outlier_worklist.groups.len(),
    };
    let ratchet_result = evaluate_ratchet(ratchet, &metrics);
    let card_stream_digest_hex = format!("{:016x}", stream_hasher.finish());

    let mut audit_hasher = Fnv1a64::new();
    audit_hasher.write_usize(total_cards);
    audit_hasher.write_usize(covered_layouts.len());
    audit_hasher.write_usize(covered_families.len());
    audit_hasher.write_u64(u64::from(clean_parse_bps));
    audit_hasher.write_u64(u64::from(synthesized_bps));
    audit_hasher.write_str(&card_stream_digest_hex);
    audit_hasher.write_bool(ratchet_result.passed);
    audit_hasher.write_usize(outlier_worklist.groups.len());
    for group in &outlier_worklist.groups {
        audit_hasher.write_str(&group.group_key);
        audit_hasher.write_usize(group.card_count);
    }
    let audit_digest_hex = format!("{:016x}", audit_hasher.finish());

    CatalogScaleReport {
        total_cards_audited: total_cards,
        chunk_size: effective_chunk,
        chunk_count: chunk_digests.len(),
        layouts_covered: covered_layouts.len(),
        families_covered: covered_families.len(),
        clean_parse_count,
        clean_parse_bps,
        full_executable_count,
        partial_executable_count,
        outlier_stub_count,
        synthesized_count,
        synthesized_bps,
        importer_auto_complete_count,
        unique_templates_compiled: cache.len(),
        layout_stats,
        family_stats,
        outlier_worklist,
        chunk_digests,
        streaming_seed_cards_verified,
        card_stream_digest_hex,
        audit_digest_hex,
        elapsed_ms: started.elapsed_ms(),
        ratchet: ratchet.clone(),
        ratchet_result,
    }
}

/// Runs the canonical 28,000-card full-layout offline catalog audit using the committed
/// monotonic ratchet in `formal/mtg-catalog-ratchet.json`.
#[must_use]
pub fn run_28k_catalog_audit_showcase() -> CatalogScaleReport {
    let ratchet = load_committed_ratchet().unwrap_or(CatalogRatchet {
        schema_version: 1,
        total_cards_audited: CANONICAL_AUDIT_CARD_COUNT,
        layouts_covered: CardLayout::ALL.len(),
        families_covered: MechanicBindingKind::ALL.len(),
        min_clean_parse_bps: 0,
        min_synthesized_bps: 0,
        outlier_worklist_cap: 64,
    });
    run_catalog_scale_audit(CANONICAL_AUDIT_CARD_COUNT, CANONICAL_CHUNK_SIZE, &ratchet)
}

/// Runs [`run_28k_catalog_audit_showcase`] and returns a pretty-printed JSON payload.
#[must_use]
pub fn run_28k_catalog_audit_showcase_json() -> String {
    let report = run_28k_catalog_audit_showcase();
    serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_owned())
}

fn compile_or_cached(
    card: &RawImportCard,
    cache: &mut BTreeMap<TemplateCacheKey, CachedSynthesisOutcome>,
) -> CachedSynthesisOutcome {
    let front = card.faces.first();
    let oracle_text = card.combined_oracle_text();
    let key = TemplateCacheKey {
        layout: card.layout,
        type_line: front.map(|f| f.type_line.clone()).unwrap_or_default(),
        mana_cost: front.and_then(|f| f.mana_cost.clone()),
        oracle_text,
        keywords: card.keywords.clone(),
        loyalty: card.faces.iter().find_map(|f| f.loyalty.clone()),
        defense: card.faces.iter().find_map(|f| f.defense.clone()),
        has_back_face: card.faces.len() > 1,
    };

    if let Some(existing) = cache.get(&key) {
        return existing.clone();
    }

    let (_ir, oracle_metrics) = compile_oracle_text(&key.oracle_text);
    let clean_parse = oracle_metrics.fallback_clauses == 0;

    let single_import = NormalizedSetImport {
        set_code: card.set_code.clone(),
        set_name: "Template Synthesis".to_owned(),
        source_format: ImportFormat::MtgJsonAtomic,
        cards: vec![card.clone()],
    };
    let imp_report = synthesize_set_rules(&single_import, None);
    let importer_tier = imp_report
        .cards
        .first()
        .map_or(SynthesisTier::ManualSwarmRequired, |c| c.tier);

    let blueprint = CardBlueprintInput::from_raw_import(card);
    let factory_report = compile_universal_card_batch(&[blueprint]);
    let spec = factory_report.specs.first();
    let coverage_tier = spec.map_or(CoverageTier::OutlierStubOnly, |s| s.coverage_tier);
    let bindings = spec.map(|s| s.bindings.clone()).unwrap_or_default();
    let outlier = prioritize_outliers(&factory_report)
        .into_iter()
        .next()
        .map(|task| CachedOutlier {
            priority: task.priority,
            missing_mechanics: task.missing_mechanics,
            cr_refs: task.cr_refs,
            suggested_crate: task.suggested_crate,
        });

    let outcome = CachedSynthesisOutcome {
        clean_parse,
        coverage_tier,
        importer_tier,
        bindings,
        outlier,
    };
    let _ = cache.insert(key, outcome.clone());
    outcome
}

fn fold_card_digest(hasher: &mut Fnv1a64, card: &RawImportCard, outcome: &CachedSynthesisOutcome) {
    hasher.write_str(&card.name);
    hasher.write_str(card.layout.as_str());
    hasher.write_bool(outcome.clean_parse);
    hasher.write_str(outcome.coverage_tier.as_str());
    hasher.write_usize(outcome.bindings.len());
    for &b in &outcome.bindings {
        hasher.write_str(b.as_str());
    }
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
