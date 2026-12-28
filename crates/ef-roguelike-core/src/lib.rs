//! Headless 3-plane Divergent and Simulated Universe roguelike engine.
//!
//! Provides deterministic SplitMix64 randomness, 3-plane DAG map generation and
//! traversal validation, path blessings, dual-path equations, curios, day/night
//! Golden Blood Boons, Threshold Protocol difficulty modifiers, solo and 2-4p
//! co-op expedition state, map voting, save-file extraction, and JSON snapshots.

#![forbid(unsafe_code)]

pub mod divergent;
pub mod map;
pub mod map_dag_and_relic_synergy_bounds;
pub mod party;
pub mod rng;
pub mod run;

pub use divergent::{
    Blessing, BlessingEnhancement, BlessingTier, Curio, CurioKind, DayNightPhase,
    DivergentEquation, EquationStatus, EquationTier, GoldenBloodBoon, HsrPath,
    MAX_THRESHOLD_PROTOCOL, ProtocolModifiers, ThresholdProtocol, add_blessing_counts,
    blessing_path_weight, evaluate_equations, evaluate_equations_from_counts,
};
pub use map::{
    DomainKind, DomainNode, NodeId, PLANE_COUNT, PlaneIndex, PlaneMap, VisitState, select_next_node,
};
pub use map_dag_and_relic_synergy_bounds::{
    BoundedRelicInventory, DagAuditReport, DagNodeKind, DagNodeSpec, MAP_DAG_KANI_HARNESS_COUNT,
    MAX_DAG_NODES, MAX_RELIC_STACKS_PER_TYPE, MAX_RELIC_SYNERGY_BONUS_BPS, MAX_TOTAL_RELIC_SLOTS,
    MapDagBoundsError, RunHpState, apply_hp_delta_pure, can_add_relic_stack_pure,
    can_enter_boss_gate_pure, check_boss_gate, validate_roguelike_map_dag,
};
pub use party::{
    ExpeditionMode, MAX_COOP_SEATS, MIN_COOP_SEATS, MapVoteTally, SquadHp, pooled_path_counts,
};
pub use rng::RunRng;
pub use run::{RoguelikeError, RoguelikeRunState, RunSaveFile};
