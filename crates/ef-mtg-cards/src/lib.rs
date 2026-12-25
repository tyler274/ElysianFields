//! Headless typed card effect AST, offline MTGJSON v5 subset importer, and staple registry.

pub mod ast;
pub mod mtgjson;
pub mod staples;

pub use ast::{
    ActivatedAbilityBlueprint, CardBlueprint, CardType, CardTypeLine, EffectNode, RampEntry,
    Supertype, TapRequirement, TargetFilter, TriggerCondition, TriggeredAbilityBlueprint,
};
pub use mtgjson::{
    CardImportError, ImportDiagnostic, ImportReport, MtgJsonCard, MtgJsonSet, parse_mana_cost,
    parse_mtgjson_set_json,
};
pub use staples::{CardRegistry, evergreen_staples};
