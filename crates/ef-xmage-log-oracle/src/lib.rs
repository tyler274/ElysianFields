//! XMage `CardTestPlayerBase`/`CardTestMultiPlayerBase` DSL transpiler and
//! Card-Forge / MTGO / Cockatrice text game log differential oracle.

#![forbid(unsafe_code)]

pub mod diff;
pub mod error;
pub mod fixtures;
pub mod ir;
pub mod log_turn_order_and_action_bounds;
pub mod logs;
pub mod report;
pub mod xmage_dsl;

pub use diff::{
    DivergenceKind, OracleDiffReport, StateDivergence, compare_snapshots, compare_traces,
    verify_trace_assertions,
};
pub use error::XmageOracleError;
pub use ir::{
    OracleTrace, TraceAssertion, TraceEvent, TracePhase, TraceSnapshot, TraceSourceKind, TraceZone,
};
pub use log_turn_order_and_action_bounds::{
    DEFAULT_ACTIONS_PER_TURN_CAP, DEFAULT_LOG_TURN_CAP, LogActionAccounting, LogActionOutcome,
    LogBoundsError, MAX_ACTIONS_PER_TURN_CAP, MAX_LOG_TURN_CAP,
    XMAGE_LOG_BOUNDS_KANI_HARNESS_COUNT, clamp_actions_per_turn_cap_pure, clamp_turn_cap_pure,
    validate_action_conservation_pure, validate_monotonic_turn_pure,
    validate_turn_action_count_pure, validate_turn_sequence,
};
pub use logs::{parse_card_forge_log, parse_cockatrice_log, parse_game_log, parse_mtgo_mort_log};
pub use report::{
    FixtureParitySummary, XmageLogOracleReport, run_xmage_log_oracle_showcase,
    run_xmage_log_oracle_showcase_json, run_xmage_log_oracle_showcase_result,
};
pub use xmage_dsl::{parse_xmage_java_test, transpile_xmage_to_scenario};
