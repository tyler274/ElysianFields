#![forbid(unsafe_code)]

use ef_mtg_rules::{FormatRules, GameEngine, PlayerId};
use ef_mtg_scenario_dsl::{
    AssertionLedger, AssertionOutcome, DEFAULT_LOOP_WINDOW, DEFAULT_SCENARIO_STEP_CAP,
    LoopDetectionOutcome, LoopDetector, LoopStateFingerprint, MANDATORY_LOOP_RULE_REF,
    MAX_SCENARIO_STEPS, MIN_SCENARIO_STEPS, SCENARIO_DSL_BOUNDS_KANI_HARNESS_COUNT,
    ScenarioBoundsError, ScenarioBuilder, ScenarioCategory, all_tournament_scenarios,
    clamp_scenario_step_cap_pure, run_all_tournament_scenarios, validate_monotonic_step_index_pure,
    verify_zone_conservation,
};

#[test]
fn step_bounds_and_assertion_ledger_overflow_safety() {
    assert_eq!(SCENARIO_DSL_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(DEFAULT_SCENARIO_STEP_CAP, DEFAULT_LOOP_WINDOW as u32);
    assert_eq!(clamp_scenario_step_cap_pure(0), MIN_SCENARIO_STEPS);
    assert_eq!(
        clamp_scenario_step_cap_pure(MIN_SCENARIO_STEPS),
        MIN_SCENARIO_STEPS
    );
    assert_eq!(
        clamp_scenario_step_cap_pure(MAX_SCENARIO_STEPS),
        MAX_SCENARIO_STEPS
    );
    assert_eq!(
        clamp_scenario_step_cap_pure(MAX_SCENARIO_STEPS + 1),
        MAX_SCENARIO_STEPS
    );
    assert_eq!(clamp_scenario_step_cap_pure(u32::MAX), MAX_SCENARIO_STEPS);

    // Exact cap edge with raw_cap == 0 clamped to 1.
    assert_eq!(validate_monotonic_step_index_pure(None, 0, 0), Ok(0));
    assert_eq!(
        validate_monotonic_step_index_pure(None, 1, 0),
        Err(ScenarioBoundsError::StepCapExhausted {
            step_index: 1,
            cap: 1,
        })
    );
    // Decreasing step index rejected.
    assert_eq!(
        validate_monotonic_step_index_pure(Some(5), 2, 100),
        Err(ScenarioBoundsError::NonMonotonicStepIndex {
            prev: 5,
            candidate: 2,
        })
    );
    // Exact upper step within MAX_SCENARIO_STEPS succeeds; MAX_SCENARIO_STEPS fails.
    assert_eq!(
        validate_monotonic_step_index_pure(
            Some(MAX_SCENARIO_STEPS - 2),
            MAX_SCENARIO_STEPS - 1,
            u32::MAX
        ),
        Ok(MAX_SCENARIO_STEPS - 1)
    );
    assert_eq!(
        validate_monotonic_step_index_pure(
            Some(MAX_SCENARIO_STEPS - 1),
            MAX_SCENARIO_STEPS,
            u32::MAX
        ),
        Err(ScenarioBoundsError::StepCapExhausted {
            step_index: MAX_SCENARIO_STEPS,
            cap: MAX_SCENARIO_STEPS,
        })
    );

    // Conservation uses u64 widening so u32::MAX + 1 does not wrap to equal u32::MAX.
    let wrapped = AssertionLedger {
        passed: u32::MAX,
        failed: 1,
        executed: u32::MAX,
    };
    assert!(!wrapped.is_conserved());
    assert_eq!(
        wrapped.validate_conservation(),
        Err(ScenarioBoundsError::AssertionCountMismatch {
            passed: u32::MAX,
            failed: 1,
            executed: u32::MAX,
        })
    );

    // Both Passed and Failed overflow cleanly at executed == u32::MAX.
    let failed_maxed = AssertionLedger {
        passed: 0,
        failed: u32::MAX,
        executed: u32::MAX,
    };
    assert_eq!(
        failed_maxed.record_checked(AssertionOutcome::Failed),
        Err(ScenarioBoundsError::CounterOverflow)
    );
    assert_eq!(
        failed_maxed.record_checked(AssertionOutcome::Passed),
        Err(ScenarioBoundsError::CounterOverflow)
    );
}

#[test]
fn loop_detector_window_clamp_wire_validation_and_engine_fingerprint() {
    assert_eq!(LoopDetector::new(0).max_window(), 2);
    assert_eq!(LoopDetector::new(1).max_window(), 2);
    assert_eq!(LoopDetector::default().max_window(), DEFAULT_LOOP_WINDOW);

    // Valid LoopDetectionOutcome variants round-trip through JSON.
    for outcome in [
        LoopDetectionOutcome::NoLoop,
        LoopDetectionOutcome::MandatoryInfiniteDraw {
            cycle_len: 3,
            rule_ref: MANDATORY_LOOP_RULE_REF,
        },
        LoopDetectionOutcome::InterruptibleLoopAlert {
            active_player: PlayerId(2),
        },
    ] {
        let json = serde_json::to_string(&outcome).expect("serialize outcome");
        let rt: LoopDetectionOutcome = serde_json::from_str(&json).expect("deserialize outcome");
        assert_eq!(rt, outcome);
    }

    // Tampered rule_ref on MandatoryInfiniteDraw fails deserialization closed.
    let bad_wire = r#"{"kind":"mandatory_infinite_draw","cycle_len":2,"rule_ref":"CR 999.9z"}"#;
    assert!(serde_json::from_str::<LoopDetectionOutcome>(bad_wire).is_err());

    // Engine fingerprint is deterministic and sensitive to trigger_signature.
    let engine =
        GameEngine::new(FormatRules::Standard, vec![PlayerId(1), PlayerId(2)]).expect("new engine");
    assert!(verify_zone_conservation(&engine).is_empty());
    let fp1 = LoopStateFingerprint::from_engine(&engine, 1);
    let fp2 = LoopStateFingerprint::from_engine(&engine, 1);
    let fp3 = LoopStateFingerprint::from_engine(&engine, 2);
    assert_eq!(fp1, fp2);
    assert_ne!(fp1, fp3);
}

#[test]
fn custom_scenario_builder_and_suite_digest_determinism() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);

    // Passing custom scenario records exact assertion count and deterministic digest.
    let passing = ScenarioBuilder::new("QA-01", "Life Check", ScenarioCategory::StackPriority)
        .with_players(vec![p1, p2])
        .cr_ref("CR 119.1")
        .set_life(p1, 17)
        .assert_life(p1, 17);
    let out1 = passing.execute().expect("execute passing scenario 1");
    let out2 = passing.execute().expect("execute passing scenario 2");
    assert!(out1.passed);
    assert!(out1.failures.is_empty());
    assert_eq!(out1.assertions_checked, 2);
    assert_eq!(out1.digest, out2.digest);

    // Failing assertion surfaces structured failure without panicking.
    let failing = ScenarioBuilder::new("QA-02", "Life Mismatch", ScenarioCategory::StackPriority)
        .with_players(vec![p1, p2])
        .set_life(p1, 17)
        .assert_life(p1, 20);
    let fail_out = failing.execute().expect("execute failing scenario");
    assert!(!fail_out.passed);
    assert_eq!(fail_out.failures.len(), 1);
    assert_eq!(fail_out.assertions_checked, 2);
    assert_ne!(fail_out.digest, out1.digest);

    // Suite determinism and clean-room JSON serialization.
    assert_eq!(all_tournament_scenarios().len(), 40);
    let s1 = run_all_tournament_scenarios(None);
    let s2 = run_all_tournament_scenarios(None);
    assert_eq!(s1.suite_hash, s2.suite_hash);
    assert_eq!(s1.total, 40);
    assert_eq!(s1.passed_count, 40);
    assert_eq!(s1.failed_count, 0);
    assert!(s1.passed);

    let json = serde_json::to_string(&s1).expect("serialize suite report");
    assert!(!json.contains(concat!("/", "ho", "me/")));
    assert!(!json.contains(concat!("/", "t", "mp/")));
}
