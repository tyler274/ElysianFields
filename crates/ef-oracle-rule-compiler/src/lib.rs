//! Deterministic Oracle text to typed IR rule compiler covering triggered, activated,
//! static CR 613 layer, replacement/prevention CR 614–616, modal, and X-cost templates.
//!
//! Bridges `ef-mtg-oracle`, `ef-mtg-cr`, `ef-mtg-mechanics`, `ef-mtg-card-factory`,
//! and `ef-mtg-catalog-scale` with `#![forbid(unsafe_code)]`, zero new external crates,
//! and full `wasm32` compatibility.

#![forbid(unsafe_code)]

pub mod ast;
pub mod audit;
pub mod compiler;
pub mod error;
pub mod report;

pub use ast::{
    ActivatedCost, ActivatedCostKind, CompilationStatus, CompiledCardRules, CompiledEffectSummary,
    CompiledRule, ControllerScope, CrCitation, DurationKind, ManaSymbolIr, ModalChoice, ModalMode,
    ReplacementKind, ReplacementTemplate, StaticLayerEffect, TapCostKind, TargetCount, TargetKind,
    TargetSelector, TriggerCondition, TriggerKind, UnsupportedClause, UnsupportedReason, XCostSpec,
    find_missing_cr_citations,
};
pub use audit::{
    BatchCompilationAudit, audit_blueprints, audit_catalog_chunks, audit_catalog_scale_corpus,
    combined_reference_corpus,
};
pub use compiler::{
    CARDNAME_TOKEN, OracleToken, compile_card_rules, compile_oracle_card, normalize_self_name,
    tokenize_oracle_line, tokenize_oracle_line_strict,
};
pub use error::OracleCompilerError;
pub use report::{
    OracleRuleCompilerReport, run_oracle_rule_compiler_showcase,
    run_oracle_rule_compiler_showcase_json, template_showcase_blueprints,
};
