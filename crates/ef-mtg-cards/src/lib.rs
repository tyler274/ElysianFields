//! Headless typed card effect AST, offline MTGJSON v5 subset importer, and staple registry.

#![forbid(unsafe_code)]

pub mod ast;
pub mod catalog_integrity_audit;
pub mod conformance_staples;
pub mod conformance_staples_r10;
pub mod conformance_staples_r11;
pub mod conformance_staples_r13;
pub mod conformance_staples_r2;
pub mod conformance_staples_r3;
pub mod conformance_staples_r4;
pub mod conformance_staples_r5;
pub mod conformance_staples_r6;
pub mod conformance_staples_r7;
pub mod conformance_staples_r8;
pub mod conformance_staples_r9;
pub mod effect_ir;
pub mod mtgjson;
pub mod staples;

pub use ast::{
    ActivatedAbilityBlueprint, CardBlueprint, CardType, CardTypeLine, EffectNode, RampEntry,
    Supertype, TapRequirement, TargetFilter, TriggerCondition, TriggeredAbilityBlueprint,
};
pub use catalog_integrity_audit::{
    CARDS_AUDIT_KANI_HARNESS_COUNT, CardAuditExpectation, CatalogAuditError, CatalogAuditReport,
    MAX_BOUNDED_MANA_VALUE, MAX_BOUNDED_STAT, MIN_BOUNDED_STAT, SingletonExemption, WUBRG_MASK_MAX,
    are_stats_bounded_pure, audit_card_catalog, audit_conformance_staples_catalog,
    audit_conformance_staples_r2_catalog, audit_conformance_staples_r3_catalog,
    audit_conformance_staples_r4_catalog, audit_conformance_staples_r5_catalog,
    audit_conformance_staples_r6_catalog, audit_conformance_staples_r7_catalog,
    audit_conformance_staples_r8_catalog, audit_conformance_staples_r9_catalog,
    audit_conformance_staples_r10_catalog, audit_conformance_staples_r11_catalog,
    audit_conformance_staples_r13_catalog, audit_evergreen_staples_catalog,
    audit_expanded_commander_staples_catalog, audit_single_card, catalog_order_independent_digest,
    check_mana_value_consistency, is_valid_wubrg_mask_pure,
};
pub use conformance_staples::conformance_staples;
pub use conformance_staples_r2::conformance_staples_round2;
pub use conformance_staples_r3::conformance_staples_round3;
pub use conformance_staples_r4::conformance_staples_round4;
pub use conformance_staples_r5::conformance_staples_round5;
pub use conformance_staples_r6::conformance_staples_round6;
pub use conformance_staples_r7::conformance_staples_round7;
pub use conformance_staples_r8::conformance_staples_round8;
pub use conformance_staples_r9::conformance_staples_round9;
pub use conformance_staples_r10::conformance_staples_round10;
pub use conformance_staples_r11::conformance_staples_round11;
pub use conformance_staples_r13::conformance_staples_round13;
pub use effect_ir::{
    ActivatedIr, CardEffectIr, CardEffectIrReport, CardIrSummaryEntry, CostIr, EffectIr, FilterIr,
    KeywordIr, MAX_EFFECT_IR_CLAUSES, MAX_EFFECT_IR_ORACLE_BYTES, ModalIr, ReplacementIr,
    StaplePackIrSummary, StaticIr, TargetIr, TriggerEventIr, TriggerIr,
    compile_expanded_staple_pack_ir, compile_oracle_text_to_ir,
};
pub use mtgjson::{
    CardImportError, ImportDiagnostic, ImportReport, MtgJsonCard, MtgJsonSet, parse_mana_cost,
    parse_mtgjson_set_json,
};
pub use staples::{CardRegistry, evergreen_staples, expanded_commander_staple_pack};
