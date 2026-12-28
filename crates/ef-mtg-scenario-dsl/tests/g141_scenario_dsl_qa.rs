#![forbid(unsafe_code)]

use ef_mtg_rules::{FormatRules, GameAction, GameEngine, ObjectId, PlayerId};
use ef_mtg_scenario_dsl::{
    AssertionLedger, AssertionOutcome, DEFAULT_LOOP_WINDOW, LoopDetectionOutcome, LoopDetector,
    LoopStateFingerprint, MANDATORY_LOOP_RULE_REF, MAX_LOOP_WINDOW, MAX_SCENARIO_STEPS,
    MIN_SCENARIO_STEPS, ScenarioBoundsError, ScenarioBuilder, ScenarioCategory, ScenarioStep,
    clamp_scenario_step_cap_pure, run_all_tournament_scenarios, validate_monotonic_step_index_pure,
    verify_zone_conservation,
};

fn sample_fp(tag: &str, trigger_signature: u64) -> LoopStateFingerprint {
    LoopStateFingerprint {
        phase_tag: tag.to_owned(),
        stack_hash: 0x1234_5678,
        zone_hash: 0x9ABC_DEF0,
        trigger_signature,
    }
}

#[test]
fn step_cap_clamping_monotonic_index_and_assertion_ledger_conservation() {
    assert_eq!(clamp_scenario_step_cap_pure(0), MIN_SCENARIO_STEPS);
    assert_eq!(clamp_scenario_step_cap_pure(u32::MAX), MAX_SCENARIO_STEPS);
    assert_eq!(clamp_scenario_step_cap_pure(128), 128);

    assert_eq!(validate_monotonic_step_index_pure(None, 0, 10), Ok(0));
    assert_eq!(validate_monotonic_step_index_pure(Some(0), 1, 10), Ok(1));
    assert_eq!(
        validate_monotonic_step_index_pure(Some(3), 3, 10),
        Err(ScenarioBoundsError::NonMonotonicStepIndex {
            prev: 3,
            candidate: 3,
        })
    );
    assert_eq!(
        validate_monotonic_step_index_pure(Some(5), 2, 10),
        Err(ScenarioBoundsError::NonMonotonicStepIndex {
            prev: 5,
            candidate: 2,
        })
    );
    assert_eq!(
        validate_monotonic_step_index_pure(Some(9), 10, 10),
        Err(ScenarioBoundsError::StepCapExhausted {
            step_index: 10,
            cap: 10,
        })
    );

    let mut ledger = AssertionLedger::default();
    assert!(ledger.is_conserved());
    ledger = ledger
        .record_checked(AssertionOutcome::Passed)
        .expect("record pass");
    ledger = ledger
        .record_checked(AssertionOutcome::Failed)
        .expect("record fail");
    assert_eq!(ledger.passed, 1);
    assert_eq!(ledger.failed, 1);
    assert_eq!(ledger.executed, 2);
    assert_eq!(ledger.validate_conservation(), Ok(2));

    let corrupt = AssertionLedger {
        passed: 2,
        failed: 2,
        executed: 3,
    };
    assert!(!corrupt.is_conserved());
    assert_eq!(
        corrupt.record_checked(AssertionOutcome::Passed),
        Err(ScenarioBoundsError::AssertionCountMismatch {
            passed: 2,
            failed: 2,
            executed: 3,
        })
    );

    let maxed = AssertionLedger {
        passed: u32::MAX,
        failed: 0,
        executed: u32::MAX,
    };
    assert_eq!(
        maxed.record_checked(AssertionOutcome::Passed),
        Err(ScenarioBoundsError::CounterOverflow)
    );
}

#[test]
fn loop_detector_window_bounds_cycle_classification_and_serde_guards() {
    let p1 = PlayerId(1);
    assert_eq!(LoopDetector::new(0).max_window(), 2);
    assert_eq!(LoopDetector::new(usize::MAX).max_window(), MAX_LOOP_WINDOW);
    assert_eq!(LoopDetector::default().max_window(), DEFAULT_LOOP_WINDOW);

    // Mandatory 3-step cycle triggers CR 104.4b MandatoryInfiniteDraw.
    let mut detector = LoopDetector::new(4);
    assert_eq!(
        detector.observe(sample_fp("Main1", 1), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        detector.observe(sample_fp("Main1", 2), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        detector.observe(sample_fp("Main1", 3), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        detector.observe(sample_fp("Main1", 1), true, p1),
        LoopDetectionOutcome::MandatoryInfiniteDraw {
            cycle_len: 3,
            rule_ref: MANDATORY_LOOP_RULE_REF,
        }
    );

    // Interruptible cycle yields InterruptibleLoopAlert.
    assert_eq!(
        detector.observe(sample_fp("Main1", 2), false, p1),
        LoopDetectionOutcome::InterruptibleLoopAlert { active_player: p1 }
    );

    // Reset clears history cleanly.
    detector.reset();
    assert_eq!(detector.history_len(), 0);
    assert_eq!(
        detector.observe(sample_fp("Main1", 1), true, p1),
        LoopDetectionOutcome::NoLoop
    );

    // Forged rule_ref in serialized MandatoryInfiniteDraw fails closed.
    let forged = r#"{"kind":"mandatory_infinite_draw","cycle_len":2,"rule_ref":"CR 999.9z"}"#;
    assert!(serde_json::from_str::<LoopDetectionOutcome>(forged).is_err());

    // Valid outcome round-trips losslessly.
    let valid = LoopDetectionOutcome::MandatoryInfiniteDraw {
        cycle_len: 2,
        rule_ref: MANDATORY_LOOP_RULE_REF,
    };
    let encoded = serde_json::to_string(&valid).expect("serialize loop outcome");
    let decoded: LoopDetectionOutcome =
        serde_json::from_str(&encoded).expect("deserialize loop outcome");
    assert_eq!(decoded, valid);
}

#[test]
fn dsl_guards_step_caps_illegal_actions_and_malformed_json() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);

    // AdvancePhase exceeding MAX_SCENARIO_STEPS fails closed as an assertion failure.
    let excessive_phase = ScenarioBuilder::new(
        "G141-PHASE-CAP",
        "AdvancePhase cap guard",
        ScenarioCategory::StackPriority,
    )
    .with_players(vec![p1, p2])
    .step(ScenarioStep::AdvancePhase {
        steps: (MAX_SCENARIO_STEPS as usize) + 1,
    })
    .execute()
    .expect("executes with recorded cap failure");
    assert!(!excessive_phase.passed);
    assert!(
        excessive_phase
            .failures
            .iter()
            .any(|f| f.description == "advance phase step cap")
    );

    // Scenario script exceeding MAX_SCENARIO_STEPS stops and fails closed.
    let mut builder = ScenarioBuilder::new(
        "G141-STEP-CAP",
        "Script step cap guard",
        ScenarioCategory::LoopsAndDraws,
    )
    .with_players(vec![p1, p2]);
    for _ in 0..=(MAX_SCENARIO_STEPS as usize) {
        builder = builder.set_life(p1, 40);
    }
    let over_steps = builder
        .execute()
        .expect("executes with step cap failure recorded");
    assert!(!over_steps.passed);
    assert!(
        over_steps
            .failures
            .iter()
            .any(|f| f.description == "scenario step cap")
    );

    // Submitting an illegal action (PassPriority by non-holder) records failure without panic.
    let illegal_action = ScenarioBuilder::new(
        "G141-ILLEGAL",
        "Illegal priority pass guard",
        ScenarioCategory::StackPriority,
    )
    .with_players(vec![p1, p2])
    .apply_action(p2, GameAction::PassPriority)
    .execute()
    .expect("illegal action recorded as failure");
    assert!(!illegal_action.passed);
    assert!(!illegal_action.failures.is_empty());

    // Malformed DSL JSON fails closed via serde_json error.
    assert!(serde_json::from_str::<ScenarioBuilder>("{invalid json").is_err());

    // Unknown step variant fails closed.
    let bad_step = r#"{"unknown_step":{"x":1}}"#;
    assert!(serde_json::from_str::<ScenarioStep>(bad_step).is_err());
}

#[test]
fn zone_conservation_and_tournament_suite_digests_are_deterministic() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine =
        GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("engine initializes");
    let zone_ids: Vec<_> = engine.state.game.zones.keys().copied().collect();
    engine
        .state
        .game
        .zones
        .get_mut(&zone_ids[0])
        .expect("first zone exists")
        .push_top(ObjectId(42));
    assert!(verify_zone_conservation(&engine).is_empty());
    // Injecting a duplicate ObjectId across zones must be reported.
    engine
        .state
        .game
        .zones
        .get_mut(&zone_ids[1])
        .expect("second zone exists")
        .push_top(ObjectId(42));
    assert_eq!(verify_zone_conservation(&engine).len(), 1);

    // Running the full 40-scenario suite twice yields identical digests and zero failures.
    let r1 = run_all_tournament_scenarios(None);
    let r2 = run_all_tournament_scenarios(None);
    assert_eq!(r1.total, 40);
    assert_eq!(r1.passed_count, 40);
    assert_eq!(r1.failed_count, 0);
    assert!(r1.passed);
    assert_eq!(r1.suite_hash, r2.suite_hash);
    assert_eq!(r1.outcomes, r2.outcomes);

    // Category filter matches exact category counts summed across all 6 categories.
    let mut filtered_total = 0usize;
    for cat in ScenarioCategory::ALL {
        let cat_report = run_all_tournament_scenarios(Some(cat));
        assert!(cat_report.passed);
        assert!(cat_report.outcomes.iter().all(|o| o.category == cat));
        filtered_total += cat_report.total;
    }
    assert_eq!(filtered_total, r1.total);
}
