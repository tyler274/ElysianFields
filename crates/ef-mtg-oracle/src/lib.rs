#![forbid(unsafe_code)]
//! Headless universal MTG card layout model, Oracle-to-IR compiler, and 26 wild showcase cards.

pub mod compiler;
pub mod ir_executor;
pub mod layouts;
pub mod oracle_cost_and_trigger_parser_bounds;
pub mod oracle_text_bounds_and_keywords;
pub mod showcase_cards;

pub use compiler::{
    AtomicCardEntry, AtomicCardsDoc, CompiledOracleCard, CoverageMetrics,
    MAX_ATOMIC_CARDS_JSON_BYTES, OracleError, OracleIr, ParsedModalSpell, compile_oracle_text,
    ingest_atomic_cards_json, parse_modal_spell_text,
};
pub use ef_mtg_cards::{
    ActivatedIr, CardEffectIr, CardEffectIrReport, CardIrSummaryEntry, CostIr, EffectIr, FilterIr,
    KeywordIr, ModalIr, ReplacementIr, StaplePackIrSummary, StaticIr, TargetIr, TriggerEventIr,
    TriggerIr, compile_expanded_staple_pack_ir, compile_oracle_text_to_ir,
};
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
