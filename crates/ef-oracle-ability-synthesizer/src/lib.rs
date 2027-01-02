//! Generalized MTG Oracle text to executable rules-engine IR compiler (`ef-oracle-ability-synthesizer`).
//!
//! Provides comprehensive evergreen/deciduous/Commander keyword recognition, triggered/activated/
//! modal/Saga/replacement clause parsing, atomic effect synthesis, and deterministic batch
//! coverage telemetry. Complements `ef-oracle-rule-compiler` and `ef-commander-rules-bridge` with
//! `#![forbid(unsafe_code)]`, zero new external crates, and full `wasm32` compatibility.

#![forbid(unsafe_code)]

pub mod ability_ast_depth_and_cost_bounds;
pub mod ir;
pub mod parser;
pub mod telemetry;

#[cfg(test)]
mod tests;

pub use ability_ast_depth_and_cost_bounds::{
    ABILITY_SYNTH_BOUNDS_KANI_HARNESS_COUNT, AbilitySynthBoundsError, AstBudgetState,
    DEFAULT_AST_NODE_BUDGET, DEFAULT_MAX_AST_DEPTH, MAX_AST_DEPTH, MAX_AST_NODE_BUDGET,
    MAX_SYNTH_MANA_VALUE, MIN_AST_DEPTH, MIN_AST_NODE_BUDGET, ManaCostPips, clamp_ast_depth,
    clamp_ast_node_budget, clamp_max_ast_depth, clamp_u32, clamp_u64, count_compiled_ir_nodes,
    validate_ast_step, validate_compiled_ir_node_budget, validate_mana_cost_synthesis,
};

pub use ir::{
    ActivatedClause, AtomicEffect, CompilationGrade, CompiledAbilityIr, CostAtom,
    CostReductionSpec, EffectAmount, KeywordAbility, KeywordGrantSpec, LordBuffSpec, ManaKind,
    ManaProductionSpec, ModalClause, ModalModeSpec, OracleCardInput, PredefinedTokenKind,
    ReplacementEffectIr, SagaChapterClause, StaticEffectIr, StaticRestrictionKind, TapAction,
    TokenSpec, TriggerClause, TriggerEvent, WipeAction,
};
pub use parser::{
    classify_predefined_token, compute_ir_digest, extract_effects_from_text, normalize_oracle_text,
    parse_cost_reductions, parse_enters_tapped_unless, parse_intervening_if, parse_keyword_grants,
    parse_lord_buffs, parse_mana_production, parse_single_keyword, parse_static_effects,
    parse_token_specs, strip_reminder_text, synthesize_card_ir,
};
pub use telemetry::{
    BatchSynthesisReport, FNV1A_OFFSET_BASIS, FNV1A_PRIME, SynthesizerShowcaseSummary,
    UnsupportedDiagnostic, fnv1a_64_bytes, fnv1a_64_str, showcase_oracle_ability_synthesizer,
    showcase_sample_cards, synthesize_batch_report,
};

/// Stateless, deterministic Oracle text to rules-engine IR synthesizer.
#[derive(Debug, Clone, Copy, Default)]
pub struct OracleAbilitySynthesizer;

impl OracleAbilitySynthesizer {
    /// Creates a new [`OracleAbilitySynthesizer`].
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Compiles a single card's Oracle text into a [`CompiledAbilityIr`].
    #[must_use]
    pub fn synthesize(&self, card: &OracleCardInput) -> CompiledAbilityIr {
        synthesize_card_ir(card)
    }

    /// Compiles a batch of cards and returns exact coverage telemetry and FNV-1a digest.
    #[must_use]
    pub fn synthesize_batch(&self, cards: &[OracleCardInput]) -> BatchSynthesisReport {
        synthesize_batch_report(cards)
    }
}
