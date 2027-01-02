#![forbid(unsafe_code)]
//! Headless universal MTG card layout model, Oracle-to-IR compiler, and 26 wild showcase cards.

pub mod compiler;
pub mod ir_executor;
pub mod layouts;
pub mod oracle_cost_and_trigger_parser_bounds;
pub mod oracle_text_bounds_and_keywords;
pub mod showcase_cards;

pub use compiler::{
    AtomicCardBulkEntry, AtomicCardEntry, AtomicCardsBulkReport, AtomicCardsDoc,
    AtomicCardsLeadershipSkills, AtomicCardsSkippedEntry, CompiledOracleCard, CoverageMetrics,
    MAX_ATOMIC_CARDS_JSON_BYTES, MAX_ATOMIC_SKIP_SAMPLES, OracleError, OracleIr, ParsedModalSpell,
    compile_oracle_text, ingest_atomic_cards_json, ingest_atomic_cards_json_with_limit,
    ingest_atomic_cards_reader, ingest_atomic_cards_reader_with_limit, parse_modal_spell_text,
};
pub use ef_mtg_cards::{
    ActivatedIr, CardBlueprint, CardEffectIr, CardEffectIrReport, CardIrSummaryEntry, CardRegistry,
    CardType, CostIr, EffectIr, EffectNode, FilterIr, KeywordIr, ModalIr, ReplacementIr,
    StaplePackIrSummary, StaticIr, TapRequirement, TargetIr, TriggerEventIr, TriggerIr,
    compile_expanded_staple_pack_ir, compile_oracle_text_to_ir,
};

/// Merges all 14 built-in `ef-mtg-cards` registries into one deterministic [`CardRegistry`].
///
/// Registries are merged in deterministic order (`evergreen_staples`,
/// `expanded_commander_staple_pack`, `conformance_staples`, and
/// `conformance_staples_round2`..`round13`, omitting absent round 12).
#[must_use]
pub fn full_builtin_card_registry() -> ef_mtg_cards::CardRegistry {
    let mut merged = ef_mtg_cards::CardRegistry::new();
    for reg in [
        ef_mtg_cards::evergreen_staples(),
        ef_mtg_cards::expanded_commander_staple_pack(),
        ef_mtg_cards::conformance_staples(),
        ef_mtg_cards::conformance_staples_round2(),
        ef_mtg_cards::conformance_staples_round3(),
        ef_mtg_cards::conformance_staples_round4(),
        ef_mtg_cards::conformance_staples_round5(),
        ef_mtg_cards::conformance_staples_round6(),
        ef_mtg_cards::conformance_staples_round7(),
        ef_mtg_cards::conformance_staples_round8(),
        ef_mtg_cards::conformance_staples_round9(),
        ef_mtg_cards::conformance_staples_round10(),
        ef_mtg_cards::conformance_staples_round11(),
        ef_mtg_cards::conformance_staples_round13(),
    ] {
        for bp in reg.all() {
            let _ = merged.register(bp.clone());
        }
    }
    merged
}
pub use ir_executor::{
    IrExecutionContext, IrExecutionEvent, IrExecutionReceipt, IrTargetRef, MAX_IR_SEQUENCE_DEPTH,
    MAX_IR_TOKENS_PER_EFFECT, MAX_IR_TOTAL_TOKENS, apply_ir_receipt_to_game_state,
    execute_card_effect_ir, execute_oracle_text_ir,
};
pub use layouts::{
    CardFace, CardLayout, CopyOverlay, DayNightGlobal, FaceDownCharacteristics, FaceDownState,
    MutateStack, PhasingState, UniversalCardDef,
};
pub use oracle_cost_and_trigger_parser_bounds::{
    MAX_GENERIC_PIP_VALUE, MAX_HYBRID_PIPS, MAX_MANA_COST_BYTES, MAX_MANA_COST_TOKENS,
    MAX_PHYREXIAN_PIPS, MAX_X_PIPS, ManaCostBoundsError, ManaPipToken,
    ORACLE_COST_TRIGGER_KANI_HARNESS_COUNT, OracleTriggerClassification, OracleTriggerKind,
    ParsedManaCostSummary, classify_oracle_triggers_bounded, cost_envelope_valid_pure,
    mana_pip_value_pure, parse_mana_cost_bounded, trigger_mask_from_kind_pure,
};
pub use oracle_text_bounds_and_keywords::{
    ExtractedKeywordKind, MAX_KEYWORD_PARAM, MAX_ORACLE_BYTES, MAX_ORACLE_KEYWORDS,
    MAX_ORACLE_LINES, ORACLE_AUDIT_KANI_HARNESS_COUNT, OracleBoundsSummary,
    OracleKeywordAuditReport, OracleTextBoundsError, check_oracle_text_limits_pure,
    extract_keywords_bounded, is_valid_keyword_param_pure, validate_oracle_text_bounds,
};
pub use showcase_cards::wild_showcase_catalog;
