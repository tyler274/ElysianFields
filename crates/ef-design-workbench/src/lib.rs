//! Conflict-free modular game-design authoring, multi-pack collision detection,
//! deterministic integer balance analytics, and Commander precon validation.
//!
//! Designed so parallel design lanes can author planetary card sets, 100-card
//! Commander precons, multi-phase boss encounters, Roguelike relics/equations,
//! and 3D stage summon cues in isolated per-pack manifests without collisions.

#![forbid(unsafe_code)]

pub mod balance;
pub mod lint;
pub mod pack_balance_and_curve_bounds;
pub mod schema;
pub mod showcase;
pub mod validator;

pub use balance::{
    ColorPieStats, DesignBalanceReport, ManaCurveStats, PowerBudgetAnomaly, RarityStats,
    analyze_balance, fnv1a_64,
};
pub use lint::{LintFinding, LintSeverity, LintTarget, SpoilerPolicy, lint_design_pack_text};
pub use pack_balance_and_curve_bounds::{
    BPS_MAX, MAX_CURVE_BUCKETS, WORKBENCH_BOUNDS_KANI_HARNESS_COUNT, WorkbenchBoundsError,
    clamp_balance_bps_pure, clamp_color_pie_shares_bps, color_share_bps_pure,
    sum_curve_buckets_pure, validate_curve_conservation_pure, validate_mana_curve_stats,
    validate_unique_pack_card_ids,
};
pub use schema::{
    AbilitySpec, CardBlueprint, CardSupertype, CardType, DesignPack, DesignWorkbenchError,
    EncounterBlueprint, EncounterPhase, PackHeader, PreconBlueprint, PreconCardSlot,
    RelicBlueprint, RelicKind, SpellEffectTiming,
};
pub use showcase::{
    DesignWorkbenchShowcase, showcase_design_workbench, showcase_design_workbench_json,
};
pub use validator::{
    MergeError, MergedDesignSet, PackValidationReport, PreconValidationSummary, ValidationIssue,
    ValidationIssueKind, merge_design_packs, validate_design_pack,
    validate_design_pack_with_catalog, validate_merged_packs,
};
