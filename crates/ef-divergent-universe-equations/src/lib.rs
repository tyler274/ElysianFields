//! Slay-the-Spire x HSR Divergent Universe run-deck, 12-Path Equation synergy
//! engine, Curios, branching Occurrences, and Ascension `A0`-`A20` scaling.

#![forbid(unsafe_code)]

pub mod ascension;
pub mod curios;
pub mod engine;
pub mod equation_activation_and_blessing_cap_bounds;
pub mod equations;
pub mod error;
pub mod extraction_scaling_and_retention;
pub mod interop;
pub mod occurrences;
pub mod paths;
pub mod rng;
pub mod showcase;

pub use ascension::{
    AscensionLevel, AscensionModifiers, BossPhaseMode, MAX_ASCENSION, MAX_THRESHOLD_PROTOCOL_EQUIV,
    MIN_ASCENSION,
};
pub use curios::{
    Curio, CurioAggregate, CurioBreakPenalty, CurioId, CurioPolarity, CurioState, CurioUseOutcome,
    aggregate_curio_modifiers, starter_curio_catalog, trigger_curio_use,
};
pub use engine::{
    DEFAULT_BASE_MAX_HP, DEFAULT_STARTING_FRAGMENTS, DivergentRunState, EffectiveRunModifiers,
    ReplayCommand, RunEvent, RunSnapshot, RunStatus,
};
pub use equation_activation_and_blessing_cap_bounds::{
    DEFAULT_PATH_BLESSING_CAP, EQUATION_BOUNDS_KANI_HARNESS_COUNT, EQUATION_TIER_1_PRIMARY,
    EQUATION_TIER_1_SECONDARY, EQUATION_TIER_2_PRIMARY, EQUATION_TIER_2_SECONDARY,
    EQUATION_TIER_3_PRIMARY, EQUATION_TIER_3_SECONDARY, EquationActivationBoundsReport,
    EquationTierThreshold, HARD_PATH_BLESSING_CAP, add_blessing_clamped_pure,
    clamp_blessing_count_pure, compute_equation_synergy_bps_pure, effective_blessing_cap_pure,
    evaluate_equation_bounds, highest_equation_tier_pure, is_equation_active_pure,
};
pub use equations::{
    Blessing, BlessingEnhancement, BlessingId, BlessingRarity, DivergentEquation,
    EquationActivation, EquationBonus, EquationId, EquationTier, EvaluatedEquation,
    compute_path_counts, evaluate_all_equations, evaluate_equation, evaluate_path_resonances,
    starter_blessing_catalog, starter_equation_catalog,
};
pub use error::DivergentError;
pub use extraction_scaling_and_retention::{
    BASE_BPS, EXTRACTION_SAFETY_KANI_HARNESS_COUNT, ExtractionCarryoverLedger,
    ExtractionOutcomeKind, ExtractionScalingResult, MAX_HAZARD_MULTIPLIER_BPS,
    MAX_REWARD_MULTIPLIER_BPS, MAX_SCALING_ASCENSION, compute_extraction_scaling,
    settle_extraction_outcome,
};
pub use occurrences::{
    ChoiceCost, OccurrenceChoice, OccurrenceEvent, OccurrenceId, OccurrenceOutcome,
    OutcomeTableEntry, select_weighted_outcome, starter_occurrence_catalog,
};
pub use paths::{PathId, PathResonanceStatus, ResonanceStage, SpoilerTier};
pub use rng::{ReplayDigest, SplitMix64, mix64};
pub use showcase::{
    AscensionComparison, DivergentUniverseShowcase, SHOWCASE_SEED, run_divergent_universe_showcase,
    run_divergent_universe_showcase_json,
};
