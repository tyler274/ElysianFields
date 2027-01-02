//! XMage `CardTestPlayerBase`/`CardTestMultiPlayerBase` DSL transpiler and
//! Card-Forge / MTGO / Cockatrice text game log differential oracle.

#![forbid(unsafe_code)]

pub mod ai_runner;
pub mod commander_parity;
pub mod conformance_ledger;
pub mod diff;
pub mod error;
pub mod fixtures;
pub mod ir;
pub mod live_batch_executor;
pub mod log_turn_order_and_action_bounds;
pub mod logs;
pub mod report;
pub mod staple_card_specs;
pub mod synth_ir_bridge;
pub mod xmage_dsl;

pub use ai_runner::{
    AiCorpusParityReport, AiFileParitySummary, AiRunnerConfig, AiTestCaseResult, AiTestOutcome,
    keywords_from_overlay, render_ai_parity_markdown, run_ai_corpus_dir, run_ai_java_sources,
    run_single_ai_test, seat_from_java_player,
};
pub use commander_parity::{
    AutoPassScenarioResult, CARD_FORGE_4P_DIVERGENT_TAX_LOG, CARD_FORGE_4P_TAX_REDIRECT_LOG,
    CommanderOracleParityReport, CommanderTaxCaseResult, CommanderTaxParityReport,
    ResponseOpportunity, SmartAutoPassParityReport, XMAGE_4P_COMMANDER_TAX_REDIRECT_TEST,
    evaluate_autopass_scenario, run_commander_oracle_parity_json,
    run_commander_oracle_parity_result, run_commander_tax_and_replacement_suite,
    run_smart_autopass_parity_suite,
};
pub use conformance_ledger::{
    ClassifiedTestCase, ConformanceBucket, GapLedgerReport, JunitTestCase, RankedFrequencyEntry,
    SuspectQuirkSample, classify_test_case, default_known_card_names, render_gap_ledger_markdown,
    scan_corpus_dir, scan_java_sources, split_junit_test_methods,
};
pub use diff::{
    DivergenceKind, OracleDiffReport, StateDivergence, compare_snapshots, compare_traces,
    verify_trace_assertions,
};
pub use error::XmageOracleError;
pub use ir::{
    MAX_ORACLE_INPUT_BYTES, MAX_PLACE_CARD_COPIES, OracleTrace, TraceAssertion, TraceEvent,
    TracePhase, TraceSnapshot, TraceSourceKind, TraceZone,
};
pub use live_batch_executor::{
    ExecSeat, LiveBatchExecReport, LiveExecBucket, LiveExecIrOp, LiveExecMismatch,
    LiveExecRankEntry, LiveExecTestResult, OracleHydration, build_oracle_hydration_map,
    builtin_catalog_card_count, execute_corpus_dir, execute_corpus_dir_with_hydration,
    execute_java_sources, execute_java_sources_with_hydration, execute_single_java_test,
    execute_single_java_test_with_consts, execute_single_java_test_with_hydration,
    render_live_exec_markdown,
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
