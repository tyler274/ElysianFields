//! Full CR 613.1–613.11 continuous-effect and CR 613.8 dependency-cycle solver
//! with deterministic timestamp tiebreaks.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean implementation covering
//! Layers 1a–7e, CR 613.3 CDA-first partitioning, CR 613.6 multi-layer lock-in,
//! CR 613.8a/b/c dynamic dependency re-evaluation with Tarjan sink-SCC cycle
//! breaking, CR 613.10 player effects, and CR 613.11 game-rule effects.

#![forbid(unsafe_code)]

pub mod dependency;
pub mod error;
pub mod fixtures;
pub mod report;
pub mod solver;
pub mod types;

pub use dependency::{
    CycleBreakRecord, DependencyEdge, DependencyGraph, DependencyReason, affected_object_ids,
    build_dependency_graph, effect_exists, evaluate_dependency, pick_next_effect,
};
pub use error::LayerSolverError;
pub use fixtures::{
    JudgeFixture, blood_moon_and_urborg, dress_down_and_magus_of_the_moon, dryad_and_blood_moon,
    humility_and_opalescence, multi_layer_three_way_cycle_stress,
    mycosynth_lattice_and_march_of_the_machines, painters_servant_and_grindstone,
    three_way_layer4_cycle, yixlid_jailer_and_humility_auras,
};
pub use report::{
    FixtureSummary, LayerDependencySolverReport, run_layer_dependency_solver_showcase,
    run_layer_dependency_solver_showcase_json,
};
pub use solver::{
    AppliedStep, SkippedEffect, SolveResult, apply_effect, board_matching_ids, objects_share_color,
    solve_layers,
};
pub use types::{
    BASIC_LAND_TYPES, BoardCondition, BoardState, Color, ColorSet, ContinuousEffect, CounterKind,
    EffectGroupId, EffectId, EffectOperation, GameObject, GameRuleState, Layer, ObjectFilter,
    ObjectId, PlayerId, PlayerState, TextReplacement, Timestamp, Zone, fnv1a_64, fnv1a_64_hex,
};
