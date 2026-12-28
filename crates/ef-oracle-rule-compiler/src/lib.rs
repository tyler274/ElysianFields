//! Deterministic Oracle text to typed IR rule compiler covering triggered, activated,
//! static CR 613 layer, replacement/prevention CR 614-616, modal, and X-cost templates.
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
pub mod rule_bytecode_and_op_cap_bounds;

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
pub use rule_bytecode_and_op_cap_bounds::{
    BytecodeBoundsError, DEFAULT_BYTECODE_INSTRUCTION_CAP, DEFAULT_EXECUTION_FUEL,
    ExecutionBudgetState, MAX_BYTECODE_INSTRUCTIONS, MAX_EXECUTION_FUEL, MIN_EXECUTION_FUEL,
    RULE_COMPILER_BOUNDS_KANI_HARNESS_COUNT, clamp_fuel_budget_pure, clamp_instruction_cap_pure,
    consume_fuel_step_pure, validate_compiled_card_rule_count, validate_instruction_count_pure,
    validate_jump_target_pure, validate_jump_targets_slice,
};
