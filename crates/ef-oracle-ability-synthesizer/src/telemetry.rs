//! Batch coverage telemetry, deterministic FNV-1a digesting, and showcase helpers.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::OracleAbilitySynthesizer;
use crate::ir::{CompilationGrade, OracleCardInput};

/// Canonical 64-bit FNV-1a constants and helpers re-exported from `ef-core`.
pub use ef_core::digest::{
    FNV1A_OFFSET_BASIS_64 as FNV1A_OFFSET_BASIS, FNV1A_PRIME_64 as FNV1A_PRIME,
    fnv1a_64 as fnv1a_64_bytes, fnv1a_64_str,
};

/// Diagnostic record emitted for a card containing unsupported clauses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsupportedDiagnostic {
    /// Card name owning the unsupported clause(s).
    pub card_name: String,
    /// Grade assigned to the card (`Partial` or `Fallback`).
    pub grade: CompilationGrade,
    /// Unparsed clause strings preserved verbatim after normalization.
    pub clauses: Vec<String>,
}

/// Aggregate telemetry returned by [`synthesize_batch_report`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchSynthesisReport {
    /// Total cards processed.
    pub total_cards: usize,
    /// Cards with zero unsupported clauses (and all clauses synthesized).
    pub fully_compiled_count: usize,
    /// Cards with partial IR coverage and at least one unsupported clause.
    pub partially_compiled_count: usize,
    /// Cards where zero structured IR could be synthesized.
    pub fallback_count: usize,
    /// Coverage ratio in basis points (`0..=10_000`), counting full as 1.0 and partial as 0.5.
    pub coverage_bps: u32,
    /// Deterministic sorted histogram mapping mechanic/trigger/effect keys to occurrences.
    pub mechanic_histogram: BTreeMap<String, usize>,
    /// Diagnostics for every `Partial` or `Fallback` card.
    pub unsupported_diagnostics: Vec<UnsupportedDiagnostic>,
    /// Deterministic FNV-1a 64-bit digest combining every compiled card's digest.
    pub batch_digest: u64,
}

/// Compiles a batch of cards and returns exact coverage telemetry and deterministic digesting.
#[must_use]
pub fn synthesize_batch_report(cards: &[OracleCardInput]) -> BatchSynthesisReport {
    let synthesizer = OracleAbilitySynthesizer::new();
    let mut fully_compiled_count = 0usize;
    let mut partially_compiled_count = 0usize;
    let mut fallback_count = 0usize;
    let mut mechanic_histogram: BTreeMap<String, usize> = BTreeMap::new();
    let mut unsupported_diagnostics = Vec::new();
    let mut digest = FNV1A_OFFSET_BASIS;

    for card in cards {
        let ir = synthesizer.synthesize(card);
        digest ^= ir.ir_digest;
        digest = digest.wrapping_mul(FNV1A_PRIME);

        match ir.grade {
            CompilationGrade::Full => fully_compiled_count = fully_compiled_count.saturating_add(1),
            CompilationGrade::Partial => {
                partially_compiled_count = partially_compiled_count.saturating_add(1);
                unsupported_diagnostics.push(UnsupportedDiagnostic {
                    card_name: ir.card_name.clone(),
                    grade: ir.grade,
                    clauses: ir.unsupported_clauses.clone(),
                });
            }
            CompilationGrade::Fallback => {
                fallback_count = fallback_count.saturating_add(1);
                unsupported_diagnostics.push(UnsupportedDiagnostic {
                    card_name: ir.card_name.clone(),
                    grade: ir.grade,
                    clauses: ir.unsupported_clauses.clone(),
                });
            }
        }

        for kw in &ir.keywords {
            let entry = mechanic_histogram
                .entry(kw.mechanic_key().to_owned())
                .or_insert(0);
            *entry = entry.saturating_add(1);
        }
        for trig in &ir.triggers {
            let entry = mechanic_histogram
                .entry(trig.event.metric_key().to_owned())
                .or_insert(0);
            *entry = entry.saturating_add(1);
            for eff in &trig.effects {
                let eff_entry = mechanic_histogram
                    .entry(eff.metric_key().to_owned())
                    .or_insert(0);
                *eff_entry = eff_entry.saturating_add(1);
            }
        }
        for act in &ir.activated {
            let bucket = if act.loyalty_delta.is_some() {
                "planeswalker_loyalty"
            } else if act.is_mana_ability {
                "mana_ability"
            } else {
                "activated_ability"
            };
            let entry = mechanic_histogram.entry(bucket.to_owned()).or_insert(0);
            *entry = entry.saturating_add(1);
            for eff in &act.effects {
                let eff_entry = mechanic_histogram
                    .entry(eff.metric_key().to_owned())
                    .or_insert(0);
                *eff_entry = eff_entry.saturating_add(1);
            }
        }
        if !ir.modals.is_empty() {
            let entry = mechanic_histogram
                .entry("modal_block".to_owned())
                .or_insert(0);
            *entry = entry.saturating_add(ir.modals.len());
            for modal in &ir.modals {
                for mode in &modal.modes {
                    for eff in &mode.effects {
                        let eff_entry = mechanic_histogram
                            .entry(eff.metric_key().to_owned())
                            .or_insert(0);
                        *eff_entry = eff_entry.saturating_add(1);
                    }
                }
            }
        }
        if !ir.saga_chapters.is_empty() {
            let entry = mechanic_histogram
                .entry("saga_chapter".to_owned())
                .or_insert(0);
            *entry = entry.saturating_add(ir.saga_chapters.len());
            for chapter in &ir.saga_chapters {
                for eff in &chapter.effects {
                    let eff_entry = mechanic_histogram
                        .entry(eff.metric_key().to_owned())
                        .or_insert(0);
                    *eff_entry = eff_entry.saturating_add(1);
                }
            }
        }
        if !ir.replacements.is_empty() {
            let entry = mechanic_histogram
                .entry("replacement_effect".to_owned())
                .or_insert(0);
            *entry = entry.saturating_add(ir.replacements.len());
        }
        for st in &ir.static_effects {
            let st_entry = mechanic_histogram
                .entry(st.metric_key().to_owned())
                .or_insert(0);
            *st_entry = st_entry.saturating_add(1);
        }
        for eff in &ir.spell_effects {
            let eff_entry = mechanic_histogram
                .entry(eff.metric_key().to_owned())
                .or_insert(0);
            *eff_entry = eff_entry.saturating_add(1);
        }
    }

    let total_cards = cards.len();
    let coverage_bps = if total_cards == 0 {
        10_000
    } else {
        let weighted = (fully_compiled_count as u128)
            .saturating_mul(10_000)
            .saturating_add((partially_compiled_count as u128).saturating_mul(5_000));
        u32::try_from(weighted / (total_cards as u128)).unwrap_or(10_000)
    };

    BatchSynthesisReport {
        total_cards,
        fully_compiled_count,
        partially_compiled_count,
        fallback_count,
        coverage_bps,
        mechanic_histogram,
        unsupported_diagnostics,
        batch_digest: digest,
    }
}

/// Summary payload returned by [`showcase_oracle_ability_synthesizer`] for CLI/MCP diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynthesizerShowcaseSummary {
    /// Number of canonical showcase cards compiled.
    pub showcase_card_count: usize,
    /// Number of fully compiled cards.
    pub fully_compiled_count: usize,
    /// Number of partially compiled cards.
    pub partially_compiled_count: usize,
    /// Coverage ratio in basis points.
    pub coverage_bps: u32,
    /// Distinct mechanic keys observed in the showcase batch.
    pub distinct_mechanics: usize,
    /// Deterministic batch FNV-1a digest.
    pub batch_digest: u64,
    /// Whether the showcase met expected coverage invariants.
    pub all_ok: bool,
}

/// Canonical showcase corpus spanning iconic Commander staples and edge-case mechanics.
#[must_use]
pub fn showcase_sample_cards() -> Vec<OracleCardInput> {
    vec![
        OracleCardInput::new("Sol Ring", "Artifact", "{T}: Add {C}{C}.")
            .with_mana_cost("{1}"),
        OracleCardInput::new(
            "Rhystic Study",
            "Enchantment",
            "Whenever an opponent casts a spell, you may draw a card unless that player pays {1}.",
        )
        .with_mana_cost("{2}{U}"),
        OracleCardInput::new(
            "Cyclonic Rift",
            "Instant",
            "Return target nonland permanent you don't control to its owner's hand.\nOverload {6}{U}",
        )
        .with_mana_cost("{1}{U}"),
        OracleCardInput::new(
            "Cryptic Command",
            "Instant",
            "Choose two \u{2014}\n\u{2022} Counter target spell.\n\u{2022} Return target permanent to its owner's hand.\n\u{2022} Tap all creatures your opponents control.\n\u{2022} Draw a card.",
        )
        .with_mana_cost("{1}{U}{U}{U}"),
        OracleCardInput::new(
            "Wrath of God",
            "Sorcery",
            "Destroy all creatures. They can't be regenerated.",
        )
        .with_mana_cost("{2}{W}{W}"),
        OracleCardInput::new(
            "Counterspell",
            "Instant",
            "Counter target spell.",
        )
        .with_mana_cost("{U}{U}"),
        OracleCardInput::new(
            "Demonic Tutor",
            "Sorcery",
            "Search your library for a card, put that card into your hand, then shuffle.",
        )
        .with_mana_cost("{1}{B}"),
        OracleCardInput::new(
            "Shahrazad",
            "Sorcery",
            "Players play a Magic subgame, using their libraries as their decks.",
        )
        .with_mana_cost("{W}{W}"),
    ]
}

/// Runs the deterministic synthesizer showcase across canonical Commander staples.
#[must_use]
pub fn showcase_oracle_ability_synthesizer() -> SynthesizerShowcaseSummary {
    let cards = showcase_sample_cards();
    let report = synthesize_batch_report(&cards);
    let all_ok = report.fallback_count == 0
        && report.coverage_bps == 10_000
        && !report.mechanic_histogram.is_empty();
    SynthesizerShowcaseSummary {
        showcase_card_count: report.total_cards,
        fully_compiled_count: report.fully_compiled_count,
        partially_compiled_count: report.partially_compiled_count,
        coverage_bps: report.coverage_bps,
        distinct_mechanics: report.mechanic_histogram.len(),
        batch_digest: report.batch_digest,
        all_ok,
    }
}
