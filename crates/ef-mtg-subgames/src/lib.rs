#![forbid(unsafe_code)]
//! Headless CR 727 recursive subgames, CR 613.8 dependency graph, CR 614/616
//! replacement DAG, and CR 601.2f/605 casting pipeline.

pub mod boundary_and_cycle_guards;
pub mod casting;
pub mod dependencies;
pub mod replacement_dag;
pub mod subgame;
pub mod subgame_stack_depth_and_return_bounds;

pub use boundary_and_cycle_guards::{
    DEFAULT_MAX_REPLACEMENT_STEPS, ReplacementDagError, ReplacementDagNode,
    ReplacementDagResolution, SUBGAME_GUARDS_KANI_HARNESS_COUNT, SubgameBoundaryAudit,
    SubgameBoundaryError, SubgameBoundarySnapshot, SubgameBoundaryTransition,
    advance_bounded_step_pure, canonical_tiebreak_cmp_pure, resolve_replacement_dag_bounded,
    validate_subgame_boundary,
};

pub use casting::{
    AlternateCost, CastOutcome, CastRollbackError, CostModifier, ManaAbilitySpec, PaymentOption,
    attempt_cast_with_rollback, compute_total_cost, resolve_mana_ability,
};
pub use dependencies::{
    DependentEffect, LayerEvalReport, LayerTraceEntry, OrderReason, evaluate_with_dependencies,
};
pub use replacement_dag::{
    ReplacementChoiceOrder, ReplacementEvent, ReplacementEventKind, ReplacementKind,
    ReplacementOutcome, ReplacementPriority, ReplacementRule, resolve_replacement_chain,
};
pub use subgame::{
    SubgameConfig, SubgameError, SubgameFrame, SubgameLossPenalty, SubgameResolutionReport,
    SubgameSession, compute_life_loss,
};
pub use subgame_stack_depth_and_return_bounds::{
    BoundedSubgameReturnStack, DEFAULT_SUBGAME_DEPTH_CAP, HARD_SUBGAME_DEPTH_CAP, OwnedCardSlot,
    SUBGAME_STACK_BOUNDS_KANI_HARNESS_COUNT, SubgameReturnFrame, SubgameStackBoundsError,
    can_push_subgame_pure, resolve_parent_life_after_subgame_pure, try_pop_subgame_pure,
    verify_ownership_restoration, verify_ownership_restoration_pair_pure,
};
