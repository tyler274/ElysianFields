//! Targeted QA regression tests for tutorial / color-challenge step monotonicity,
//! invalid-step fail-closed handling, and pure-ASCII display labels.
#![forbid(unsafe_code)]

use ef_mtg_tutorial::{
    COLOR_BIT_B, COLOR_BIT_G, COLOR_BIT_R, COLOR_BIT_U, COLOR_BIT_W, CommanderScenarioDeckState,
    CommanderScenarioId, DirectorError, GuidanceDirector, GuidanceLevel, HintTriggerReason,
    LessonId, MAX_COMPLETION_BPS, MAX_DIRECTOR_SNAPSHOT_BYTES, PlayerEvent, STEPS_PER_SCENARIO,
    ScenarioAction, StepEvalOutcome, TOTAL_SCENARIO_STEPS, apnap_seating_order,
    compute_completion_ratio_bps, default_commander_scenario_deck,
    evaluate_commander_cast_legality, has_four_distinct_seats, validate_apnap_trigger_order,
};

#[test]
fn director_step_monotonicity_recovery_and_snapshot_bounds() {
    let mut director = GuidanceDirector::new(GuidanceLevel::HandHeld);
    assert!(!director.is_lesson_complete());
    assert!(!director.is_curriculum_complete());

    // All curriculum labels and prompts must be strictly printable ASCII.
    for lesson in director.curriculum().lessons() {
        assert!(lesson.title.is_ascii(), "non-ASCII title: {}", lesson.title);
        for step in &lesson.steps {
            assert!(
                step.step_id.is_ascii(),
                "non-ASCII step_id: {}",
                step.step_id
            );
            assert!(
                step.prompt.headline.is_ascii(),
                "non-ASCII headline: {}",
                step.prompt.headline
            );
            assert!(
                step.prompt.plain_language_explanation.is_ascii(),
                "non-ASCII explanation: {}",
                step.prompt.plain_language_explanation
            );
            assert!(
                step.recovery_hint.is_ascii(),
                "non-ASCII recovery_hint: {}",
                step.recovery_hint
            );
        }
    }

    director
        .start_lesson(LessonId::ManaAndCasting)
        .expect("start lesson");
    assert_eq!(director.current_step_index(), 0);

    // Mismatched goal step_id must NOT advance progress.
    let mismatch = director.on_player_event(PlayerEvent::MatchedGoal {
        step_id: "wrong.step.id".to_owned(),
    });
    assert!(mismatch.is_none());
    assert_eq!(director.current_step_index(), 0);

    // Wrong action triggers gentle recovery without advancing step.
    let wrong = director.on_player_event(PlayerEvent::WrongAction {
        attempted_label: "Attack early".to_owned(),
        reason: "No mana paid".to_owned(),
    });
    assert!(matches!(
        wrong,
        Some((HintTriggerReason::GentleRecovery, _))
    ));
    assert_eq!(director.current_step_index(), 0);
    assert!(director.rewind_offered());

    // Complete every lesson strictly monotonically and verify deduplicated completion list.
    for &lesson_id in &LessonId::ALL {
        director.start_lesson(lesson_id).expect("start lesson");
        let step_ids: Vec<String> = director
            .active_lesson_spec()
            .expect("active lesson")
            .steps
            .iter()
            .map(|s| s.step_id.clone())
            .collect();
        for (idx, step_id) in step_ids.into_iter().enumerate() {
            assert_eq!(director.current_step_index(), idx);
            let _ = director.on_player_event(PlayerEvent::MatchedGoal { step_id });
            assert_eq!(director.current_step_index(), idx + 1);
        }
        assert!(director.is_lesson_complete());
    }
    assert!(director.is_curriculum_complete());
    assert_eq!(director.completed_lessons().len(), LessonId::ALL.len());

    // Snapshot round-trip and oversized rejection.
    let json = director.to_snapshot_json().expect("serialize");
    let restored = GuidanceDirector::from_snapshot_json(&json).expect("restore");
    assert_eq!(restored, director);

    let oversized = " ".repeat(MAX_DIRECTOR_SNAPSHOT_BYTES + 1);
    assert!(matches!(
        GuidanceDirector::from_snapshot_json(&oversized),
        Err(DirectorError::SnapshotTooLarge { .. })
    ));
}

#[test]
fn commander_scenario_deck_checks_apnap_tax_ci_invalid_steps_and_ascii_labels() {
    let deck = default_commander_scenario_deck();
    for spec in &deck {
        assert!(spec.title.is_ascii());
        assert_eq!(spec.steps.len(), STEPS_PER_SCENARIO);
        for step in &spec.steps {
            assert!(step.slug.is_ascii());
            assert!(step.prompt.is_ascii());
            assert!(step.hint.is_ascii());
        }
    }

    for seat in 0u8..4 {
        let order = apnap_seating_order(seat);
        assert!(has_four_distinct_seats(order));
        assert!(validate_apnap_trigger_order(seat, order));
    }
    assert!(!has_four_distinct_seats([0, 0, 1, 2]));
    assert!(!validate_apnap_trigger_order(1, [0, 1, 2, 3]));

    let check_ok =
        evaluate_commander_cast_legality(COLOR_BIT_U | COLOR_BIT_G, COLOR_BIT_U, 2, 3, 7);
    assert!(check_ok.legal_to_cast);
    assert_eq!(check_ok.commander_tax, 4);
    assert_eq!(check_ok.total_mana_cost, 7);

    let check_off =
        evaluate_commander_cast_legality(COLOR_BIT_W | COLOR_BIT_B, COLOR_BIT_R, 0, 1, 10);
    assert!(!check_off.color_identity_legal);
    assert!(!check_off.legal_to_cast);

    assert_eq!(compute_completion_ratio_bps(5, 0), 0);
    assert_eq!(compute_completion_ratio_bps(99, 12), MAX_COMPLETION_BPS);

    let mut state = CommanderScenarioDeckState::new(2);
    assert_eq!(state.completion_ratio_bps(), 0);
    let initial_digest = state.digest_hex();

    // Out-of-range step index fails closed without altering progress or digest.
    assert_eq!(
        state.evaluate_step(
            CommanderScenarioId::ApnapFourSeatOrdering,
            9,
            ScenarioAction::EnableHoldPriority,
        ),
        StepEvalOutcome::InvalidStepIndex
    );
    assert_eq!(state.digest_hex(), initial_digest);

    // Wrong APNAP order returns Incorrect without advancing step count.
    assert!(matches!(
        state.evaluate_step(
            CommanderScenarioId::ApnapFourSeatOrdering,
            0,
            ScenarioAction::OrderApnapSeats {
                order: [0, 1, 2, 3]
            },
        ),
        StepEvalOutcome::Incorrect { .. }
    ));
    assert_eq!(state.completed_step_count(), 0);

    // Valid APNAP step advances once, and duplicate completion returns AlreadyCompleted.
    assert!(matches!(
        state.evaluate_step(
            CommanderScenarioId::ApnapFourSeatOrdering,
            0,
            ScenarioAction::OrderApnapSeats {
                order: [2, 3, 0, 1]
            },
        ),
        StepEvalOutcome::Passed { .. }
    ));
    assert_eq!(state.completed_step_count(), 1);
    assert!(matches!(
        state.evaluate_step(
            CommanderScenarioId::ApnapFourSeatOrdering,
            0,
            ScenarioAction::OrderApnapSeats {
                order: [2, 3, 0, 1]
            },
        ),
        StepEvalOutcome::AlreadyCompleted { .. }
    ));
    assert_eq!(state.completed_step_count(), 1);
    assert_ne!(state.digest_hex(), initial_digest);
    assert_eq!(TOTAL_SCENARIO_STEPS, 12);
}
