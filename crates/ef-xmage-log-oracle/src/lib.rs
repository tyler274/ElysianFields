//! XMage `CardTestPlayerBase`/`CardTestMultiPlayerBase` DSL transpiler and
//! Card-Forge / MTGO / Cockatrice text game log differential oracle.

#![forbid(unsafe_code)]

pub mod diff;
pub mod error;
pub mod fixtures;
pub mod ir;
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
pub use logs::{parse_card_forge_log, parse_cockatrice_log, parse_game_log, parse_mtgo_mort_log};
pub use report::{
    FixtureParitySummary, XmageLogOracleReport, run_xmage_log_oracle_showcase,
    run_xmage_log_oracle_showcase_json, run_xmage_log_oracle_showcase_result,
};
pub use xmage_dsl::{parse_xmage_java_test, transpile_xmage_to_scenario};
