//! Headless typed card effect AST, offline MTGJSON v5 subset importer, and staple registry.

#![forbid(unsafe_code)]

pub mod ast;
pub mod catalog_integrity_audit;
pub mod mtgjson;
pub mod staples;

pub use ast::{
    ActivatedAbilityBlueprint, CardBlueprint, CardType, CardTypeLine, EffectNode, RampEntry,
    Supertype, TapRequirement, TargetFilter, TriggerCondition, TriggeredAbilityBlueprint,
};
pub use catalog_integrity_audit::{
    CARDS_AUDIT_KANI_HARNESS_COUNT, CardAuditExpectation, CatalogAuditError, CatalogAuditReport,
    MAX_BOUNDED_MANA_VALUE, MAX_BOUNDED_STAT, MIN_BOUNDED_STAT, SingletonExemption, WUBRG_MASK_MAX,
    are_stats_bounded_pure, audit_card_catalog, audit_evergreen_staples_catalog, audit_single_card,
    catalog_order_independent_digest, check_mana_value_consistency, is_valid_wubrg_mask_pure,
};
pub use mtgjson::{
    CardImportError, ImportDiagnostic, ImportReport, MtgJsonCard, MtgJsonSet, parse_mana_cost,
    parse_mtgjson_set_json,
};
pub use staples::{CardRegistry, evergreen_staples};
