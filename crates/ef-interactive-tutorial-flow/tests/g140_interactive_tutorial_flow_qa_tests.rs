//! Integration QA tests for `ef-interactive-tutorial-flow` covering chapter
//! progression gates, 3-tier hint clamping, skip/resume bounds, completion
//! idempotency, malformed-save rejection, and deterministic digests.

#![forbid(unsafe_code)]

use ef_interactive_tutorial_flow::showcase::canonical_chapter_commands;
use ef_interactive_tutorial_flow::{
    HintTier, InteractiveTutorialEngine, ONBOARDING_MODULE_COUNT, OnboardingModuleId,
    OnboardingStepOutcome, OnboardingTrackState, PlayerStepCommand, StepOutcome,
    TOTAL_ONBOARDING_STEPS, TutorialChapterId, default_onboarding_modules, latch_completed_step,
    model_skip_tutorial_transition, ordered_chapter_specs, showcase_interactive_tutorial,
    showcase_interactive_tutorial_json,
};

#[test]
fn chapter_progression_lock_gates_and_hint_tier_ceiling_hold() {
    let mut engine = InteractiveTutorialEngine::new();
    // Chapter 2+ start locked until prior chapters are completed.
    assert!(
        engine
            .start_chapter(TutorialChapterId::CombatBlockingKeywords)
            .is_err()
    );
    assert!(
        engine
            .start_chapter(TutorialChapterId::DeckbuildingImportsRule0)
            .is_err()
    );

    // Chapter 1 starts cleanly; hints escalate Nudge -> Specific -> ShowExactClick and clamp.
    assert!(
        engine
            .start_chapter(TutorialChapterId::LandsManaCasting)
            .is_ok()
    );
    let mut tiers = Vec::new();
    for _ in 0..5 {
        tiers.push(engine.request_hint().expect("hint").tier);
    }
    assert_eq!(
        tiers,
        vec![
            HintTier::Nudge,
            HintTier::Specific,
            HintTier::ShowExactClick,
            HintTier::ShowExactClick,
            HintTier::ShowExactClick,
        ]
    );

    // Wrong command triggers forgiving MistakePaused and undo restores step 0.
    let mistake = engine.submit_command(PlayerStepCommand::CastSpell {
        card_id: "trail_scout".to_owned(),
        target: None,
    });
    assert!(matches!(mistake, Ok(StepOutcome::MistakePaused { .. })));
    assert!(matches!(
        engine.undo_last_step(),
        Ok(StepOutcome::Undone {
            restored_step_index: 0,
            ..
        })
    ));

    // Completing chapter 1 unlocks chapter 2 and replaying stays idempotent.
    for cmd in canonical_chapter_commands(TutorialChapterId::LandsManaCasting) {
        let _ = engine.submit_command(cmd).expect("canonical step");
    }
    let completed_before = engine.progress_save().completed_chapters.len();
    assert_eq!(completed_before, 1);
    let digest_before = engine.deterministic_digest();

    assert!(
        engine
            .replay_chapter(TutorialChapterId::LandsManaCasting)
            .is_ok()
    );
    for cmd in canonical_chapter_commands(TutorialChapterId::LandsManaCasting) {
        let _ = engine.submit_command(cmd).expect("replay step");
    }
    assert_eq!(
        engine.progress_save().completed_chapters.len(),
        completed_before
    );
    assert_eq!(engine.progress_save().completion_percent(), 20);
    assert_ne!(engine.deterministic_digest(), digest_before);
    assert_eq!(engine.deterministic_digest().len(), 16);
    assert!(
        engine.progress_save().records[TutorialChapterId::LandsManaCasting.slug()].completions == 2
    );
}

#[test]
fn skip_resume_and_onboarding_completion_idempotency_hold() {
    let mut engine = InteractiveTutorialEngine::new();
    engine.skip_tutorial();
    assert!(engine.is_skipped());
    engine.resume_tutorial();
    assert!(!engine.is_skipped());

    // Pure onboarding helpers: monotonic mask latching and non-destructive skip.
    let mask0 = 0_u16;
    let mask1 = latch_completed_step(mask0, 0);
    assert_eq!(latch_completed_step(mask1, 0), mask1);
    assert_eq!(latch_completed_step(mask1, TOTAL_ONBOARDING_STEPS), mask1);
    let (starters, designs, skipped_mask) = model_skip_tutorial_transition(3, 5, 0x01, 0xF2);
    assert_eq!(starters, 3);
    assert_eq!(designs, 5);
    assert_eq!(skipped_mask, 0x03);

    // Track state completion idempotency, skip preservation, and OOB guard.
    let mut track = OnboardingTrackState::new(3, 5);
    assert_eq!(default_onboarding_modules().len(), ONBOARDING_MODULE_COUNT);
    assert_eq!(
        track.submit_action(TOTAL_ONBOARDING_STEPS, "noop"),
        OnboardingStepOutcome::InvalidStepIndex {
            global_index: TOTAL_ONBOARDING_STEPS,
        }
    );
    assert!(matches!(
        track.submit_action(0, "wrong_action"),
        OnboardingStepOutcome::RetryHint { .. }
    ));

    let first_digest = track.digest_hex();
    let step0 = default_onboarding_modules()[0].steps[0];
    assert!(matches!(
        track.submit_action(step0.global_index, step0.expected_action_id),
        OnboardingStepOutcome::StepCompleted { .. }
    ));
    assert_eq!(
        track.submit_action(step0.global_index, step0.expected_action_id),
        OnboardingStepOutcome::AlreadyCompleted {
            global_index: step0.global_index,
        }
    );
    assert_ne!(track.digest_hex(), first_digest);

    let completed_mask = track.completed_step_mask;
    track.skip_module(OnboardingModuleId::Rule0PrivacyAndBanlist);
    track.skip_entire_tutorial();
    track.skip_entire_tutorial();
    assert!(track.is_track_finished());
    assert_eq!(track.completed_step_mask, completed_mask);
    assert_eq!(track.starter_decks_intact, 3);
    assert_eq!(track.learned_designs_retained, 5);
}

#[test]
fn showcase_save_roundtrip_and_digests_are_deterministic_and_ascii() {
    let first = showcase_interactive_tutorial();
    let second = showcase_interactive_tutorial();
    assert_eq!(first, second);
    assert_eq!(first.chapters_completed, TutorialChapterId::ALL.len());
    assert_eq!(first.completion_percent, 100);
    assert!(first.mistake_undo_verified);
    assert!(first.save_round_trip_verified);
    assert_eq!(
        first.hint_tiers_observed,
        vec![
            HintTier::Nudge,
            HintTier::Specific,
            HintTier::ShowExactClick
        ]
    );
    assert!(!first.digest.is_empty());

    let json = showcase_interactive_tutorial_json();
    assert!(json.is_ascii());

    for spec in ordered_chapter_specs() {
        assert!(spec.id.title().is_ascii());
    }
    for module in default_onboarding_modules() {
        assert!(module.id.title().is_ascii());
        for step in module.steps {
            assert!(step.title.is_ascii());
            assert!(step.prompt.is_ascii());
            assert!(step.retry_hint.is_ascii());
        }
    }

    // Malformed save JSON fails closed.
    assert!(InteractiveTutorialEngine::load_save_json("{invalid").is_err());

    // Save/load round-trip preserves completion and digest.
    let mut engine = InteractiveTutorialEngine::new();
    for chapter in TutorialChapterId::ALL {
        engine.start_chapter(chapter).expect("start");
        for cmd in canonical_chapter_commands(chapter) {
            let _ = engine.submit_command(cmd).expect("step");
        }
    }
    let save_json = engine.save_json().expect("save");
    let reloaded_a = InteractiveTutorialEngine::load_save_json(&save_json).expect("reload a");
    let reloaded_b = InteractiveTutorialEngine::load_save_json(&save_json).expect("reload b");
    assert_eq!(reloaded_a.progress_save(), engine.progress_save());
    assert_eq!(
        reloaded_a.deterministic_digest(),
        reloaded_b.deterministic_digest()
    );
    assert_eq!(reloaded_a.deterministic_digest().len(), 16);
}
