//! Declarative card-scenario DSL, 40 executable tournament/judge scenarios,
//! CR 104.4b mandatory loop guard, and single-zone `ObjectId` conservation verifier.

#![forbid(unsafe_code)]

pub mod conformance_harness;
pub mod custom_fixtures;
pub mod dsl;
pub mod loop_guard;
pub mod parity_harness;
pub mod scenario_step_and_assertion_bounds;
pub mod suite;
pub mod tournament_scenarios;

pub use conformance_harness::{
    ConformanceAssertionFailure, ConformanceScenario, ConformanceScenarioResult, ConformanceStep,
    ConformanceSuiteSummary, run_conformance_scenario, run_conformance_suite,
};
pub use custom_fixtures::{
    FixtureAssertionFailure, FixtureDayNight, FixtureScenario, FixtureScenarioResult, FixtureStep,
    FixtureSuiteSummary, run_fixture_scenario, run_fixture_suite,
};
pub use parity_harness::{
    LondonMulliganHarness, MAX_SKIPPED_STEPS, ParityAssertionFailure, ParityCombatAssignment,
    ParityScenario, ParityScenarioResult, ParityStep, ParitySuiteSummary, SkipStepRule,
    SkippedStepQueue, run_parity_scenario, run_parity_suite,
};

pub use dsl::{
    ScenarioAssertionFailure, ScenarioBuilder, ScenarioCategory, ScenarioDslError, ScenarioOutcome,
    ScenarioStep, eliminate_player_cr_800_4a, find_object_zone,
};
pub use loop_guard::{
    DEFAULT_LOOP_WINDOW, LoopDetectionOutcome, LoopDetector, LoopStateFingerprint,
    MANDATORY_LOOP_RULE_REF, MAX_LOOP_WINDOW, verify_zone_conservation,
};
pub use scenario_step_and_assertion_bounds::{
    AssertionLedger, AssertionOutcome, DEFAULT_SCENARIO_STEP_CAP, MAX_SCENARIO_STEPS,
    MIN_SCENARIO_STEPS, SCENARIO_DSL_BOUNDS_KANI_HARNESS_COUNT, ScenarioBoundsError,
    clamp_scenario_step_cap_pure, validate_monotonic_step_index_pure,
};
pub use suite::{TournamentScenarioSuiteReport, run_all_tournament_scenarios};
pub use tournament_scenarios::all_tournament_scenarios;
