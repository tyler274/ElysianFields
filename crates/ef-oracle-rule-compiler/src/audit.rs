//! Batch coverage compiler auditing `ef-mtg-card-factory` and `ef-mtg-catalog-scale` corpora.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_card_factory::{
    CardBlueprintInput, canonical_showcase_batch, compile_universal_card_batch,
};
use ef_mtg_catalog_scale::{
    all_layouts_sample, generate_catalog_chunk, ratio_bps, seed_archetype_cards,
};
use ef_mtg_oracle::wild_showcase_catalog;
use serde::{Deserialize, Serialize};

use crate::ast::{CompilationStatus, CompiledCardRules, UnsupportedClause};
use crate::compiler::compile_card_rules;
use crate::error::OracleCompilerError;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

#[derive(Debug, Clone, Copy)]
struct Fnv1a64(u64);

impl Fnv1a64 {
    const fn new() -> Self {
        Self(FNV_OFFSET_BASIS)
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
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

    const fn finish(self) -> u64 {
        self.0
    }
}

/// Deterministic batch coverage audit summary over a card corpus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchCompilationAudit {
    /// Human-readable corpus identifier.
    pub corpus_label: String,
    /// Total cards audited.
    pub total_cards: usize,
    /// Total Oracle clauses processed across all cards.
    pub total_clauses: usize,
    /// Cards with [`CompilationStatus::Compiled`].
    pub compiled_cards: usize,
    /// Cards with [`CompilationStatus::Partial`].
    pub partial_cards: usize,
    /// Cards with [`CompilationStatus::Fallback`].
    pub fallback_cards: usize,
    /// Card-level compiled ratio in basis points (`0..=10_000`).
    pub compiled_bps: u32,
    /// Card-level partial ratio in basis points (`0..=10_000`).
    pub partial_bps: u32,
    /// Card-level fallback ratio in basis points (`0..=10_000`).
    pub fallback_bps: u32,
    /// Total non-fallback IR rules emitted.
    pub compiled_clauses: usize,
    /// Total unsupported fallback clauses emitted.
    pub unsupported_clauses: usize,
    /// Clause-level compiled ratio in basis points (`0..=10_000`).
    pub clause_compiled_bps: u32,
    /// Clause-level fallback ratio in basis points (`0..=10_000`).
    pub clause_fallback_bps: u32,
    /// Distinct official MTG card layouts observed.
    pub layouts_covered: usize,
    /// Distinct `ef-mtg-card-factory` mechanic binding families observed.
    pub factory_families_covered: usize,
    /// Counts per compiled rule kind label (`triggered`, `activated`, `static_layer`, etc.).
    pub rule_kind_counts: BTreeMap<String, usize>,
    /// Counts per CR section (`100`..`900`).
    pub cr_section_counts: BTreeMap<String, usize>,
    /// Sample unsupported clause diagnostics (bounded to first 25 for compact reports).
    pub sample_unsupported: Vec<UnsupportedClause>,
    /// Deterministic FNV-1a 64-bit digest formatted as 16 lowercase hex chars.
    pub digest_hex: String,
}

/// Audits an arbitrary slice of [`CardBlueprintInput`] records deterministically.
pub fn audit_blueprints(
    corpus_label: &str,
    blueprints: &[CardBlueprintInput],
) -> Result<BatchCompilationAudit, OracleCompilerError> {
    let mut compiled_list: Vec<CompiledCardRules> = Vec::with_capacity(blueprints.len());
    for bp in blueprints {
        compiled_list.push(compile_card_rules(bp)?);
    }

    let factory_batch = compile_universal_card_batch(blueprints);
    let mut total_clauses = 0usize;
    let mut compiled_cards = 0usize;
    let mut partial_cards = 0usize;
    let mut fallback_cards = 0usize;
    let mut compiled_clauses = 0usize;
    let mut unsupported_clauses = 0usize;
    let mut layouts = BTreeSet::new();
    let mut rule_kind_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut cr_section_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut sample_unsupported: Vec<UnsupportedClause> = Vec::new();
    let mut hasher = Fnv1a64::new();
    hasher.write_str(corpus_label);

    for card in &compiled_list {
        let _ = layouts.insert(card.layout);
        match card.status {
            CompilationStatus::Compiled => compiled_cards += 1,
            CompilationStatus::Partial => partial_cards += 1,
            CompilationStatus::Fallback => fallback_cards += 1,
        }

        hasher.write_str(&card.card_name);
        hasher.write_str(card.layout.as_str());
        hasher.write_str(card.status.as_str());
        hasher.write_usize(card.rules.len());

        for rule in &card.rules {
            total_clauses += 1;
            let label = rule.kind_label().to_owned();
            *rule_kind_counts.entry(label.clone()).or_insert(0) += 1;
            hasher.write_str(&label);
            if rule.is_compiled() {
                compiled_clauses += 1;
            } else {
                unsupported_clauses += 1;
            }
            for cit in rule.citations() {
                let sec_key = format!("CR {}", cit.section.base_major());
                *cr_section_counts.entry(sec_key).or_insert(0) += 1;
                hasher.write_str(&cit.label);
            }
        }

        for diag in &card.unsupported_clauses {
            if sample_unsupported.len() < 25 {
                sample_unsupported.push(diag.clone());
            }
        }
    }

    let total_cards = compiled_list.len();
    let compiled_bps = ratio_bps(compiled_cards, total_cards);
    let partial_bps = ratio_bps(partial_cards, total_cards);
    let fallback_bps = ratio_bps(fallback_cards, total_cards);
    let clause_compiled_bps = ratio_bps(compiled_clauses, total_clauses);
    let clause_fallback_bps = ratio_bps(unsupported_clauses, total_clauses);
    let digest_hex = format!("{:016x}", hasher.finish());

    Ok(BatchCompilationAudit {
        corpus_label: corpus_label.to_owned(),
        total_cards,
        total_clauses,
        compiled_cards,
        partial_cards,
        fallback_cards,
        compiled_bps,
        partial_bps,
        fallback_bps,
        compiled_clauses,
        unsupported_clauses,
        clause_compiled_bps,
        clause_fallback_bps,
        layouts_covered: layouts.len(),
        factory_families_covered: factory_batch.covered_mechanic_families.len(),
        rule_kind_counts,
        cr_section_counts,
        sample_unsupported,
        digest_hex,
    })
}

/// Builds the canonical combined corpus from `ef-mtg-card-factory`, `ef-mtg-oracle`, and `ef-mtg-catalog-scale`.
#[must_use]
pub fn combined_reference_corpus() -> Vec<CardBlueprintInput> {
    let mut corpus = canonical_showcase_batch();
    for card in wild_showcase_catalog() {
        corpus.push(CardBlueprintInput::from_compiled_oracle(&card, "ORC"));
    }
    for raw in all_layouts_sample() {
        corpus.push(CardBlueprintInput::from_raw_import(&raw));
    }
    for raw in seed_archetype_cards() {
        corpus.push(CardBlueprintInput::from_raw_import(&raw));
    }
    corpus
}

/// Audits the combined reference corpus spanning all 23 layouts and 12 mechanic binding families.
pub fn audit_catalog_scale_corpus() -> Result<BatchCompilationAudit, OracleCompilerError> {
    let corpus = combined_reference_corpus();
    audit_blueprints("ef-oracle-rule-compiler-reference-corpus", &corpus)
}

/// Audits a deterministic slice of generated `ef-mtg-catalog-scale` chunks.
pub fn audit_catalog_chunks(
    chunk_count: usize,
    chunk_size: usize,
) -> Result<BatchCompilationAudit, OracleCompilerError> {
    let seed = seed_archetype_cards();
    let mut blueprints = Vec::with_capacity(chunk_count.saturating_mul(chunk_size).min(65_536));
    for chunk_idx in 0..chunk_count {
        let start = chunk_idx.saturating_mul(chunk_size);
        let chunk = generate_catalog_chunk(&seed, start, chunk_size);
        for raw in &chunk.cards {
            blueprints.push(CardBlueprintInput::from_raw_import(raw));
        }
    }
    let label = format!("catalog-scale-chunks-{chunk_count}x{chunk_size}");
    audit_blueprints(&label, &blueprints)
}
