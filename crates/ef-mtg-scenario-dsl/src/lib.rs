//! Declarative card-scenario DSL, 40 executable tournament/judge scenarios,
//! CR 104.4b mandatory loop guard, and single-zone `ObjectId` conservation verifier.

pub mod dsl;
pub mod loop_guard;
pub mod suite;
pub mod tournament_scenarios;

pub use dsl::{
    ScenarioAssertionFailure, ScenarioBuilder, ScenarioCategory, ScenarioDslError, ScenarioOutcome,
    ScenarioStep, eliminate_player_cr_800_4a, find_object_zone,
};
pub use loop_guard::{
    DEFAULT_LOOP_WINDOW, LoopDetectionOutcome, LoopDetector, LoopStateFingerprint,
    MANDATORY_LOOP_RULE_REF, verify_zone_conservation,
};
pub use suite::{TournamentScenarioSuiteReport, run_all_tournament_scenarios};
pub use tournament_scenarios::all_tournament_scenarios;
