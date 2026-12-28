//! Integration QA contracts for `ef-mtg-tutorial`:
//! five-lesson HSS curriculum sequencing, completion idempotency, hint formatting,
//! adaptive guidance thresholds, and deterministic Commander scenario digests.

#![forbid(unsafe_code)]

use ef_mtg_tutorial::{
    COACH_ON_DEMAND_WRONG_MOVE_THRESHOLD, COLOR_BIT_B, COLOR_BIT_G, COLOR_BIT_R, COLOR_BIT_U,
    COMMANDER_SCENARIO_COUNT, COMMANDER_TAX_PER_PRIOR_CAST, CommanderScenarioDeckState,
    CommanderScenarioId, DEFAULT_HESITATION_THRESHOLD_SECS, GuidanceDirector, GuidanceLevel,
    HintTriggerReason, LessonId, MAX_COMPLETION_BPS, PlayerEvent, STEPS_PER_SCENARIO,
    ScenarioAction, StepEvalOutcome, TOTAL_SCENARIO_STEPS, apnap_seating_order, commander_tax_mana,
    compute_completion_ratio_bps, default_commander_scenario_deck,
    evaluate_commander_cast_legality, has_four_distinct_seats, is_color_identity_legal,
};

#[test]
fn hss_curriculum_lesson_sequence_completion_and_hint_formatting() {
    let mut director = GuidanceDirector::new(GuidanceLevel::HandHeld);
    assert_eq!(director.curriculum().lessons().len(), LessonId::ALL.len());
    assert!(!director.is_curriculum_complete());

    for &lesson_id in &LessonId::ALL {
        let spec = director
            .curriculum()
            .lesson(lesson_id)
            .expect("canonical lesson must exist")
            .clone();
        assert!(!spec.steps.is_empty());
        assert!(spec.title.is_ascii());
        assert!(spec.story_setting.is_ascii());
        assert!(spec.guide_speaker.is_ascii());

        director
            .start_lesson(lesson_id)
            .expect("starting lesson succeeds");
        assert!(!director.is_lesson_complete());

        for step in &spec.steps {
            assert!(step.step_id.is_ascii() && !step.step_id.is_empty());
            assert!(step.recovery_hint.is_ascii() && !step.recovery_hint.is_empty());
            assert!(step.prompt.headline.is_ascii() && !step.prompt.headline.is_empty());
            let _ = director.on_player_event(PlayerEvent::MatchedGoal {
                step_id: step.step_id.clone(),
            });
        }
        assert!(director.is_lesson_complete());
    }

    assert!(director.is_curriculum_complete());
    assert_eq!(director.completed_lessons().len(), LessonId::ALL.len());

    director
        .start_lesson(LessonId::ManaAndCasting)
        .expect("replaying lesson succeeds");
    director.set_guidance_level(GuidanceLevel::ContextualHints);
    let first_step = director.current_step().expect("step 0 present").clone();
    let _ = director.on_player_event(PlayerEvent::MatchedGoal {
        step_id: first_step.step_id,
    });
    assert_eq!(director.completed_lessons().len(), LessonId::ALL.len());
    assert_eq!(director.guidance_level(), GuidanceLevel::ContextualHints);

    let json = director
        .to_snapshot_json()
        .expect("snapshot serialization succeeds");
    let restored = GuidanceDirector::from_snapshot_json(&json).expect("snapshot restores cleanly");
    assert_eq!(restored, director);
}

#[test]
fn commander_scenario_deck_apnap_tax_color_and_digest_bounds() {
    for seat in 0..=u8::MAX {
        let order = apnap_seating_order(seat);
        assert_eq!(order[0], seat % 4);
        assert!(has_four_distinct_seats(order));
    }
    assert!(!has_four_distinct_seats([0, 1, 2, 2]));
    assert!(!has_four_distinct_seats([0, 1, 2, 4]));

    assert_eq!(commander_tax_mana(0), 0);
    assert_eq!(commander_tax_mana(2), 2 * COMMANDER_TAX_PER_PRIOR_CAST);
    assert_eq!(commander_tax_mana(u32::MAX), u32::MAX);

    let simic = COLOR_BIT_U | COLOR_BIT_G;
    assert!(is_color_identity_legal(simic, COLOR_BIT_U));
    assert!(!is_color_identity_legal(simic, COLOR_BIT_R));
    assert!(!is_color_identity_legal(simic, COLOR_BIT_B));

    let cast_ok = evaluate_commander_cast_legality(simic, COLOR_BIT_U, 1, 3, 5);
    assert!(cast_ok.legal_to_cast);
    let cast_short = evaluate_commander_cast_legality(simic, COLOR_BIT_U, 1, 3, 4);
    assert!(!cast_short.can_afford && !cast_short.legal_to_cast);
    let cast_off = evaluate_commander_cast_legality(simic, COLOR_BIT_R, 0, 1, 10);
    assert!(!cast_off.color_identity_legal && !cast_off.legal_to_cast);

    assert_eq!(compute_completion_ratio_bps(0, 0), 0);
    assert_eq!(compute_completion_ratio_bps(99, 12), MAX_COMPLETION_BPS);

    let specs = default_commander_scenario_deck();
    assert_eq!(specs.len(), COMMANDER_SCENARIO_COUNT);
    for spec in specs {
        assert!(spec.title.is_ascii());
        for step in spec.steps {
            assert!(step.slug.is_ascii() && step.prompt.is_ascii() && step.hint.is_ascii());
        }
    }

    let mut state_a = CommanderScenarioDeckState::new(1);
    let mut state_b = CommanderScenarioDeckState::new(1);
    assert_eq!(state_a.digest_hex(), state_b.digest_hex());
    assert_eq!(state_a.digest_hex().len(), 16);

    assert_eq!(
        state_a.evaluate_step(
            CommanderScenarioId::ApnapFourSeatOrdering,
            STEPS_PER_SCENARIO as u8,
            ScenarioAction::EnableHoldPriority,
        ),
        StepEvalOutcome::InvalidStepIndex
    );

    let wrong = state_a.evaluate_step(
        CommanderScenarioId::CommanderTaxAndColorIdentity,
        0,
        ScenarioAction::VerifyCommanderTax {
            prior_casts: 2,
            submitted_tax: 2,
        },
    );
    assert!(matches!(wrong, StepEvalOutcome::Incorrect { hint, .. } if hint.is_ascii()));
    assert_ne!(state_a.digest_hex(), state_b.digest_hex());

    let script = [
        (
            CommanderScenarioId::ApnapFourSeatOrdering,
            0,
            ScenarioAction::OrderApnapSeats {
                order: [1, 2, 3, 0],
            },
        ),
        (
            CommanderScenarioId::ApnapFourSeatOrdering,
            1,
            ScenarioAction::OrderApnapSeats {
                order: [2, 3, 0, 1],
            },
        ),
        (
            CommanderScenarioId::ApnapFourSeatOrdering,
            2,
            ScenarioAction::EnableHoldPriority,
        ),
        (
            CommanderScenarioId::SmartAutoPassAndInterruptHold,
            0,
            ScenarioAction::AutoPassEmptyStack,
        ),
        (
            CommanderScenarioId::SmartAutoPassAndInterruptHold,
            1,
            ScenarioAction::EnableHoldPriority,
        ),
        (
            CommanderScenarioId::SmartAutoPassAndInterruptHold,
            2,
            ScenarioAction::ResolveInterruptOnStack,
        ),
        (
            CommanderScenarioId::CommanderTaxAndColorIdentity,
            0,
            ScenarioAction::VerifyCommanderTax {
                prior_casts: 2,
                submitted_tax: 4,
            },
        ),
        (
            CommanderScenarioId::CommanderTaxAndColorIdentity,
            1,
            ScenarioAction::CheckColorIdentity {
                commander_mask: simic,
                card_mask: COLOR_BIT_U,
                submitted_legal: true,
            },
        ),
        (
            CommanderScenarioId::CommanderTaxAndColorIdentity,
            2,
            ScenarioAction::CheckColorIdentity {
                commander_mask: simic,
                card_mask: COLOR_BIT_R,
                submitted_legal: false,
            },
        ),
        (
            CommanderScenarioId::Rule0PrivacyAndAnteSafety,
            0,
            ScenarioAction::ToggleDecklistClosed,
        ),
        (
            CommanderScenarioId::Rule0PrivacyAndAnteSafety,
            1,
            ScenarioAction::BlockStarterDeckFromAnte,
        ),
        (
            CommanderScenarioId::Rule0PrivacyAndAnteSafety,
            2,
            ScenarioAction::ConfirmLearnedDesignsPermanent,
        ),
    ];
    for (scenario, idx, action) in script {
        let out = state_b.evaluate_step(scenario, idx, action);
        assert!(matches!(
            out,
            StepEvalOutcome::Passed { .. } | StepEvalOutcome::ScenarioCompleted { .. }
        ));
    }
    assert_eq!(state_b.completed_step_count(), TOTAL_SCENARIO_STEPS as u32);
    assert_eq!(state_b.completion_ratio_bps(), MAX_COMPLETION_BPS);
    assert!(matches!(
        state_b.evaluate_step(
            CommanderScenarioId::ApnapFourSeatOrdering,
            0,
            ScenarioAction::EnableHoldPriority,
        ),
        StepEvalOutcome::AlreadyCompleted { .. }
    ));
}

#[test]
fn director_adaptive_hints_and_hesitation_thresholds_hold() {
    let mut director = GuidanceDirector::new(GuidanceLevel::CoachOnDemand);
    director
        .start_lesson(LessonId::ManaAndCasting)
        .expect("start lesson");

    assert!(
        director
            .on_player_event(PlayerEvent::Hesitated {
                elapsed_secs: DEFAULT_HESITATION_THRESHOLD_SECS,
            })
            .is_none()
    );

    let first_wrong = director.on_player_event(PlayerEvent::WrongAction {
        attempted_label: "wrong_a".to_owned(),
        reason: "not yet".to_owned(),
    });
    assert!(first_wrong.is_none());
    assert_eq!(director.wrong_move_count(), 1);

    let second_wrong = director.on_player_event(PlayerEvent::WrongAction {
        attempted_label: "wrong_b".to_owned(),
        reason: "still not".to_owned(),
    });
    assert_eq!(
        director.wrong_move_count(),
        COACH_ON_DEMAND_WRONG_MOVE_THRESHOLD
    );
    assert!(matches!(
        second_wrong,
        Some((HintTriggerReason::GentleRecovery, _))
    ));

    let asked = director.on_player_event(PlayerEvent::AskedForHint);
    assert!(matches!(
        asked,
        Some((HintTriggerReason::PlayerRequestedCoach, _))
    ));

    let _ = director.on_player_event(PlayerEvent::RequestedRewind);
    assert_eq!(director.wrong_move_count(), 0);
    assert!(!director.rewind_offered());

    director.set_guidance_level(GuidanceLevel::ContextualHints);
    assert!(
        director
            .on_player_event(PlayerEvent::Hesitated {
                elapsed_secs: DEFAULT_HESITATION_THRESHOLD_SECS - 1,
            })
            .is_none()
    );
    assert!(matches!(
        director.on_player_event(PlayerEvent::Hesitated {
            elapsed_secs: DEFAULT_HESITATION_THRESHOLD_SECS,
        }),
        Some((HintTriggerReason::HesitationAssist, _))
    ));
}
