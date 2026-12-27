//! Batch coverage telemetry, deterministic FNV-1a digesting, and showcase helpers.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::OracleAbilitySynthesizer;
use crate::ir::{CompilationGrade, OracleCardInput};

/// Deterministic FNV-1a 64-bit offset basis.
pub const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// Deterministic FNV-1a 64-bit prime.
pub const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

/// Computes a deterministic 64-bit FNV-1a digest for any UTF-8 string.
#[must_use]
pub fn fnv1a_64_str(input: &str) -> u64 {
    fnv1a_64_bytes(input.as_bytes())
}

/// Computes a deterministic 64-bit FNV-1a digest for a byte slice.
#[must_use]
pub fn fnv1a_64_bytes(bytes: &[u8]) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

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
            CompilationGrade::Full => fully_compiled_count += 1,
            CompilationGrade::Partial => {
                partially_compiled_count += 1;
                unsupported_diagnostics.push(UnsupportedDiagnostic {
                    card_name: ir.card_name.clone(),
                    grade: ir.grade,
                    clauses: ir.unsupported_clauses.clone(),
                });
            }
            CompilationGrade::Fallback => {
                fallback_count += 1;
                unsupported_diagnostics.push(UnsupportedDiagnostic {
                    card_name: ir.card_name.clone(),
                    grade: ir.grade,
                    clauses: ir.unsupported_clauses.clone(),
                });
            }
        }

        for kw in &ir.keywords {
            *mechanic_histogram
                .entry(kw.mechanic_key().to_owned())
                .or_insert(0) += 1;
        }
        for trig in &ir.triggers {
            *mechanic_histogram
                .entry(trig.event.metric_key().to_owned())
                .or_insert(0) += 1;
            for eff in &trig.effects {
                *mechanic_histogram
                    .entry(eff.metric_key().to_owned())
                    .or_insert(0) += 1;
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
            *mechanic_histogram.entry(bucket.to_owned()).or_insert(0) += 1;
            for eff in &act.effects {
                *mechanic_histogram
                    .entry(eff.metric_key().to_owned())
                    .or_insert(0) += 1;
            }
        }
        if !ir.modals.is_empty() {
            *mechanic_histogram
                .entry("modal_block".to_owned())
                .or_insert(0) += ir.modals.len();
            for modal in &ir.modals {
                for mode in &modal.modes {
                    for eff in &mode.effects {
                        *mechanic_histogram
                            .entry(eff.metric_key().to_owned())
                            .or_insert(0) += 1;
                    }
                }
            }
        }
        if !ir.saga_chapters.is_empty() {
            *mechanic_histogram
                .entry("saga_chapter".to_owned())
                .or_insert(0) += ir.saga_chapters.len();
            for chapter in &ir.saga_chapters {
                for eff in &chapter.effects {
                    *mechanic_histogram
                        .entry(eff.metric_key().to_owned())
                        .or_insert(0) += 1;
                }
            }
        }
        if !ir.replacements.is_empty() {
            *mechanic_histogram
                .entry("replacement_effect".to_owned())
                .or_insert(0) += ir.replacements.len();
        }
        for eff in &ir.spell_effects {
            *mechanic_histogram
                .entry(eff.metric_key().to_owned())
                .or_insert(0) += 1;
        }
    }

    let total_cards = cards.len();
    let coverage_bps = if total_cards == 0 {
        10_000
    } else {
        let weighted =
            (fully_compiled_count as u128) * 10_000 + (partially_compiled_count as u128) * 5_000;
        (weighted / (total_cards as u128)) as u32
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
            "Choose two —\n• Counter target spell.\n• Return target permanent to its owner's hand.\n• Tap all creatures your opponents control.\n• Draw a card.",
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
