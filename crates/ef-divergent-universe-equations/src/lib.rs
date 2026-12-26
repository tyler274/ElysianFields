//! Slay-the-Spire × HSR Divergent Universe run-deck, 12-Path Equation synergy
//! engine, Curios, branching Occurrences, and Ascension `A0`–`A20` scaling.

#![forbid(unsafe_code)]

pub mod ascension;
pub mod curios;
pub mod engine;
pub mod equations;
pub mod error;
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
pub use equations::{
    Blessing, BlessingEnhancement, BlessingId, BlessingRarity, DivergentEquation,
    EquationActivation, EquationBonus, EquationId, EquationTier, EvaluatedEquation,
    compute_path_counts, evaluate_all_equations, evaluate_equation, evaluate_path_resonances,
    starter_blessing_catalog, starter_equation_catalog,
};
pub use error::DivergentError;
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
