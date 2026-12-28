//! 1,000-pod headless multiplayer Commander chaos simulator auditing stack loops,
//! simultaneous eliminations, commander damage/tax, politics, recursive subgames,
//! and strict conservation invariants.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, and strictly deterministic.

#![forbid(unsafe_code)]

pub mod chaos_pod_turn_cap_and_seed_bounds;
pub mod error;
pub mod extreme_scale_soak_invariants;
pub mod invariants;
pub mod report;
pub mod scale_bench;
pub mod sim;

pub use chaos_pod_turn_cap_and_seed_bounds::{
    BoundedChaosPod, CHAOS_BOUNDS_KANI_HARNESS_COUNT, ChaosBoundsError, ChaosTerminationReason,
    DEFAULT_TOKEN_STORM_CAP, MAX_CHAOS_POD_PLAYERS, MAX_CHAOS_TURN_CAP, MAX_TOKEN_STORM_CAP,
    MIN_CHAOS_POD_PLAYERS, MIN_CHAOS_TURN_CAP, advance_pod_turn_pure, allocate_storm_tokens_pure,
    clamp_chaos_turn_cap_pure, clamp_pod_player_count_pure, clamp_token_storm_cap_pure,
    derive_chaos_turn_seed, derive_deterministic_rng, mix_turn_seed_pure,
};
pub use error::ChaosSimError;
pub use extreme_scale_soak_invariants::{
    BoundedChaosStack, CHAOS_POD_SEATS, ClampedLightningBurst, DEFAULT_TOKEN_BATCH_SIZE,
    EXTREME_CHAOS_KANI_HARNESS_COUNT, ExtremeScaleSoakConfig, ExtremeScaleSoakReport,
    HARD_MAX_LIFO_STACK_DEPTH, HARD_MAX_TOKEN_DRAW_CALLS, REDUCED_MOTION_LIGHTNING_MIN_COOLDOWN_MS,
    REDUCED_MOTION_LIGHTNING_PEAK_BPS, STANDARD_LIGHTNING_MIN_COOLDOWN_MS,
    STANDARD_LIGHTNING_PEAK_BPS, clamp_chaos_lightning_burst, compute_token_batch_draw_count,
    run_extreme_scale_chaos_soak, step_auto_pass_cycle,
};
pub use invariants::{
    InvariantAuditSummary, InvariantKind, InvariantViolation, check_pod_invariants,
};
pub use report::{
    BridgedCratesSummary, CommanderChaosSimReport, run_commander_chaos_sim_showcase,
    run_commander_chaos_sim_showcase_json, verify_bridged_crates,
};
pub use scale_bench::{
    DEFAULT_POLICY_MATRIX_MATCHES, DEFAULT_SCALE_BENCH_SEED, DEFAULT_SHAHRAZAD_MAX_DEPTH,
    DEFAULT_TOKEN_SWARM_CAP, DEFAULT_TOKEN_SWARM_TARGET, DEFAULT_TOKEN_SWARM_TICKS,
    LayerAndSubgameStressReport, LayerChainCaseResult, LiveToken, PolicyMatrixCell,
    PolicyMatrixCellStats, PolicyStressMatrixReport, ShahrazadNestingReport, TokenBucketKey,
    TokenSwarmBoard, TokenSwarmConfig, TokenSwarmReport, TokenSwarmTickSummary,
    run_layer_and_subgame_stress, run_policy_stress_matrix, run_token_swarm_scenario,
    step_token_swarm_tick,
};
pub use sim::{
    ActiveGoad, ChaosBatchMetrics, ChaosScenario, ChaosSimConfig, DEFAULT_CHAOS_SEED,
    DEFAULT_MAX_LOOP_STEPS, DEFAULT_MAX_SUBGAME_DEPTH, DEFAULT_MAX_TURNS_PER_POD,
    DEFAULT_TOTAL_PODS, EliminationCause, EliminationRecord, INITIAL_CARDS_PER_SEAT,
    PodOutcomeKind, PodResult, PodState, SeatState, SplitMix64, StackItem, derive_pod_seed,
    fnv1a_64, init_pod_state, run_chaos_simulation, select_pod_format, select_pod_scenario,
    simulate_chaos_pod, valid_goad_attack_targets, validate_chaos_config,
};
