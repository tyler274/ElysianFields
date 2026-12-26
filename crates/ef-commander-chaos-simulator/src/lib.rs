//! 1,000-pod headless multiplayer Commander chaos simulator auditing stack loops,
//! simultaneous eliminations, commander damage/tax, politics, recursive subgames,
//! and strict conservation invariants.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, and strictly deterministic.

#![forbid(unsafe_code)]

pub mod error;
pub mod invariants;
pub mod report;
pub mod sim;

pub use error::ChaosSimError;
pub use invariants::{
    InvariantAuditSummary, InvariantKind, InvariantViolation, check_pod_invariants,
};
pub use report::{
    BridgedCratesSummary, CommanderChaosSimReport, run_commander_chaos_sim_showcase,
    run_commander_chaos_sim_showcase_json, verify_bridged_crates,
};
pub use sim::{
    ActiveGoad, ChaosBatchMetrics, ChaosScenario, ChaosSimConfig, DEFAULT_CHAOS_SEED,
    DEFAULT_MAX_LOOP_STEPS, DEFAULT_MAX_SUBGAME_DEPTH, DEFAULT_MAX_TURNS_PER_POD,
    DEFAULT_TOTAL_PODS, EliminationCause, EliminationRecord, INITIAL_CARDS_PER_SEAT,
    PodOutcomeKind, PodResult, PodState, SeatState, SplitMix64, StackItem, derive_pod_seed,
    fnv1a_64, init_pod_state, run_chaos_simulation, select_pod_format, select_pod_scenario,
    simulate_chaos_pod, valid_goad_attack_targets, validate_chaos_config,
};
