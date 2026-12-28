#![forbid(unsafe_code)]

use ef_mtg_tutorial::{
    CommanderScenarioDeckState, CommanderScenarioId, DEFAULT_HESITATION_THRESHOLD_SECS,
    GuidanceDirector, GuidanceLevel, HintTriggerReason, LessonId, MAX_COMPLETION_BPS, PlayerEvent,
    ScenarioAction, StepEvalOutcome, TOTAL_SCENARIO_STEPS,
};

#[test]
fn guidance_director_switches_levels_triggers_hesitation_and_rejects_bad_json() {
    let mut director = GuidanceDirector::new(GuidanceLevel::HandHeld);
    director
        .start_lesson(LessonId::ManaAndCasting)
        .expect("start lesson");

    // Hesitation below threshold stays silent; meeting threshold emits a hint prompt.
    let early = director.on_player_event(PlayerEvent::Hesitated {
        elapsed_secs: DEFAULT_HESITATION_THRESHOLD_SECS.saturating_sub(1),
    });
    assert!(early.is_none());

    let hint = director.on_player_event(PlayerEvent::Hesitated {
        elapsed_secs: DEFAULT_HESITATION_THRESHOLD_SECS,
    });
    assert!(matches!(
        hint,
        Some((HintTriggerReason::HesitationAssist, _))
    ));

    for level in GuidanceLevel::ALL {
        director.set_guidance_level(level);
        assert_eq!(director.guidance_level(), level);
    }

    assert!(GuidanceDirector::from_snapshot_json("{bad json").is_err());
}

#[test]
fn commander_scenario_deck_completes_deterministically_with_ascii_prompts() {
    let mut state_a = CommanderScenarioDeckState::new(1);
    let mut state_b = CommanderScenarioDeckState::new(1);
    assert_eq!(state_a.digest_hex(), state_b.digest_hex());
    assert_eq!(TOTAL_SCENARIO_STEPS, 12);

    // Invalid scenario step index never mutates completion or digest.
    let snap = state_a.digest_hex();
    assert_eq!(
        state_a.evaluate_step(
            CommanderScenarioId::CommanderTaxAndColorIdentity,
            42,
            ScenarioAction::EnableHoldPriority,
        ),
        StepEvalOutcome::InvalidStepIndex
    );
    assert_eq!(state_a.digest_hex(), snap);

    let pass_a = state_a.evaluate_step(
        CommanderScenarioId::ApnapFourSeatOrdering,
        0,
        ScenarioAction::OrderApnapSeats {
            order: [1, 2, 3, 0],
        },
    );
    let pass_b = state_b.evaluate_step(
        CommanderScenarioId::ApnapFourSeatOrdering,
        0,
        ScenarioAction::OrderApnapSeats {
            order: [1, 2, 3, 0],
        },
    );
    assert!(matches!(pass_a, StepEvalOutcome::Passed { .. }));
    assert_eq!(pass_a, pass_b);
    assert_eq!(state_a.digest_hex(), state_b.digest_hex());
    assert!(state_a.completion_ratio_bps() > 0);
    assert!(state_a.completion_ratio_bps() <= MAX_COMPLETION_BPS);
}
