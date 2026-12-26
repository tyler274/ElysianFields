//! Integration tests for `ef-tutorial-campaign-coach`.

use ef_mtg_tutorial::GuidanceLevel;
use ef_playable_shell::SaveProfileV1;
use ef_story_campaign_ux::GuidanceLevel as StoryGuidanceLevel;
use ef_tutorial_campaign_coach::{
    CoachLessonKind, HintTier, MasteryTier, StepEvaluation, TutorialCampaignCoachReport,
    TutorialCoachError, TutorialCoachSession, canonical_coach_lessons,
    run_tutorial_campaign_coach_showcase, run_tutorial_campaign_coach_showcase_json,
};

fn complete_lesson_cleanly(session: &mut TutorialCoachSession, kind: CoachLessonKind) {
    let _ = session
        .start_lesson(kind)
        .expect("lesson should start cleanly");
    let actions: Vec<String> = session
        .active_lesson_spec()
        .expect("active lesson spec must exist")
        .steps
        .iter()
        .map(|s| s.expected_action_id.clone())
        .collect();
    for (idx, action) in actions.iter().enumerate() {
        let eval = session
            .submit_action(action)
            .expect("canonical action must succeed");
        match eval {
            StepEvaluation::StepAdvanced {
                lesson,
                lesson_complete,
                ..
            } => {
                assert_eq!(lesson, kind);
                assert_eq!(lesson_complete, idx + 1 == actions.len());
            }
            StepEvaluation::InvalidActionRecovered { .. } => {
                panic!("canonical action `{action}` should not be rejected");
            }
        }
    }
    assert!(session.is_lesson_complete(kind));
}

#[test]
fn canonical_catalog_has_five_progressive_lessons_in_order() {
    let lessons = canonical_coach_lessons();
    assert_eq!(lessons.len(), 5);

    let kinds: Vec<CoachLessonKind> = lessons.iter().map(|l| l.kind).collect();
    assert_eq!(
        kinds,
        vec![
            CoachLessonKind::TurnStructure,
            CoachLessonKind::StackAndPriority,
            CoachLessonKind::CombatAndKeywords,
            CoachLessonKind::CommanderTaxAndDamage,
            CoachLessonKind::HsrPathMechanics,
        ]
    );

    for lesson in &lessons {
        assert_eq!(lesson.steps.len(), 4);
        assert!(!lesson.linked_encounter_id.is_empty());
        assert!(!lesson.linked_boss_name.is_empty());
        assert!(!lesson.guide_speaker.is_empty());
        for step in &lesson.steps {
            assert!(!step.expected_action_id.is_empty());
            assert!(!step.cr_reference.is_empty());
            assert!(!step.hints.nudge.is_empty());
            assert!(!step.hints.highlight.is_empty());
            assert!(!step.hints.explain.is_empty());
            assert!(!step.hints.auto_demonstrate.is_empty());
        }
    }
}

#[test]
fn lesson_one_turn_structure_completes_mastered() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    complete_lesson_cleanly(&mut session, CoachLessonKind::TurnStructure);

    let summary = session.mastery_summary();
    let m = &summary.per_lesson[0];
    assert_eq!(m.lesson, CoachLessonKind::TurnStructure);
    assert!(m.completed);
    assert_eq!(m.steps_completed, 4);
    assert_eq!(m.independent_steps, 4);
    assert_eq!(m.demonstrated_steps, 0);
    assert_eq!(m.tier, MasteryTier::Mastered);
    assert_eq!(m.mastery_score_pct, 100);
}

#[test]
fn lesson_two_stack_and_priority_completes_end_to_end() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    complete_lesson_cleanly(&mut session, CoachLessonKind::StackAndPriority);
    assert!(session.is_lesson_complete(CoachLessonKind::StackAndPriority));
    assert_eq!(session.mastery_summary().per_lesson[1].steps_completed, 4);
}

#[test]
fn lesson_three_combat_and_keywords_completes_end_to_end() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    complete_lesson_cleanly(&mut session, CoachLessonKind::CombatAndKeywords);
    assert!(session.is_lesson_complete(CoachLessonKind::CombatAndKeywords));
    assert_eq!(session.mastery_summary().per_lesson[2].steps_completed, 4);
}

#[test]
fn lesson_four_commander_tax_and_damage_completes_end_to_end() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    complete_lesson_cleanly(&mut session, CoachLessonKind::CommanderTaxAndDamage);
    assert!(session.is_lesson_complete(CoachLessonKind::CommanderTaxAndDamage));
    assert_eq!(session.mastery_summary().per_lesson[3].steps_completed, 4);
}

#[test]
fn lesson_five_hsr_path_mechanics_completes_end_to_end() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    complete_lesson_cleanly(&mut session, CoachLessonKind::HsrPathMechanics);
    assert!(session.is_lesson_complete(CoachLessonKind::HsrPathMechanics));
    assert_eq!(session.mastery_summary().per_lesson[4].steps_completed, 4);
}

#[test]
fn completing_all_five_lessons_unlocks_full_mastery_and_onboarding_flag() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    for kind in CoachLessonKind::ALL {
        complete_lesson_cleanly(&mut session, kind);
    }

    assert!(session.all_lessons_complete());
    let summary = session.mastery_summary();
    assert_eq!(summary.lessons_completed, 5);
    assert_eq!(summary.total_lessons, 5);
    assert_eq!(summary.overall_mastery_pct, 100);
    assert_eq!(summary.total_independent_steps, 20);
    assert_eq!(summary.total_demonstrated_steps, 0);
    assert!(summary.recommended_guidance_level.is_some());
    assert!(session.profile().tutorial.onboarding_complete);
    assert!(session.profile().tutorial.hand_held_completed);
    assert_eq!(session.profile().tutorial.completed_lesson_ids.len(), 5);
}

#[test]
fn adaptive_hint_escalation_climbs_all_four_tiers_and_clamps() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    let _ = session
        .start_lesson(CoachLessonKind::StackAndPriority)
        .expect("start lesson");

    let h0 = session.request_hint().expect("tier 0");
    assert_eq!(h0.tier, HintTier::Nudge);
    assert!(h0.highlight_target.is_none());
    assert!(h0.auto_demo_action_id.is_none());

    let h1 = session.request_hint().expect("tier 1");
    assert_eq!(h1.tier, HintTier::Highlight);
    assert!(h1.highlight_target.is_some());
    assert!(h1.auto_demo_action_id.is_none());

    let h2 = session.request_hint().expect("tier 2");
    assert_eq!(h2.tier, HintTier::Explain);
    assert!(h2.highlight_target.is_some());
    assert!(h2.auto_demo_action_id.is_none());

    let h3 = session.request_hint().expect("tier 3");
    assert_eq!(h3.tier, HintTier::AutoDemonstrate);
    assert!(h3.highlight_target.is_some());
    assert_eq!(h3.auto_demo_action_id.as_deref(), Some("inspect_stack"));

    // Subsequent requests clamp cleanly at AutoDemonstrate.
    let h4 = session.request_hint().expect("clamped tier 3");
    assert_eq!(h4.tier, HintTier::AutoDemonstrate);
}

#[test]
fn invalid_action_recovers_gently_and_escalates_hint() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    let _ = session
        .start_lesson(CoachLessonKind::TurnStructure)
        .expect("start lesson");

    let pre_step = session.current_step_index();
    let eval = session
        .submit_action("concede_now")
        .expect("invalid action must recover, not error");

    match eval {
        StepEvaluation::InvalidActionRecovered {
            lesson,
            attempted_action_id,
            recovery_message,
            escalated_hint,
            safe_undo_offer,
            ..
        } => {
            assert_eq!(lesson, CoachLessonKind::TurnStructure);
            assert_eq!(attempted_action_id, "concede_now");
            assert!(recovery_message.contains("No worries"));
            assert_eq!(escalated_hint.tier, HintTier::Highlight);
            assert!(safe_undo_offer.is_some());
        }
        StepEvaluation::StepAdvanced { .. } => panic!("invalid action must not advance"),
    }

    assert_eq!(session.current_step_index(), pre_step);
    let m = &session.mastery_summary().per_lesson[0];
    assert_eq!(m.invalid_attempts, 1);

    // Retry with the correct action advances smoothly and resets hint tier for next step.
    let next = session
        .submit_action("play_land")
        .expect("retry must succeed");
    assert!(matches!(
        next,
        StepEvaluation::StepAdvanced {
            next_hint_tier: HintTier::Nudge,
            ..
        }
    ));
}

#[test]
fn unlimited_undo_restores_exact_state_digest_parity() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    let _ = session
        .start_lesson(CoachLessonKind::CombatAndKeywords)
        .expect("start lesson");

    let mut digests = vec![session.state_digest()];
    let actions: Vec<String> = session
        .active_lesson_spec()
        .expect("active lesson")
        .steps
        .iter()
        .map(|s| s.expected_action_id.clone())
        .collect();

    for action in &actions[..3] {
        let _ = session.submit_action(action).expect("step advance");
        digests.push(session.state_digest());
    }

    // Rewind 3 steps one at a time and verify bit-exact digest parity at every step.
    for expected_digest in digests[..3].iter().rev() {
        let outcome = session.undo().expect("undo must succeed");
        assert_eq!(outcome.restored_state_digest, *expected_digest);
        assert_eq!(session.state_digest(), *expected_digest);
    }
    assert_eq!(session.current_step_index(), 0);
    assert_eq!(session.total_undos_performed(), 3);
}

#[test]
fn heavy_repeated_undo_has_zero_punishment_on_mastery() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    let _ = session
        .start_lesson(CoachLessonKind::TurnStructure)
        .expect("start lesson");

    // Undo/redo 25 times in a row on step 0.
    for _ in 0..25 {
        let cp_digest = session.state_digest();
        let _ = session.submit_action("play_land").expect("advance");
        let outcome = session.undo().expect("unlimited undo must never refuse");
        assert_eq!(outcome.restored_state_digest, cp_digest);
    }

    assert_eq!(session.total_undos_performed(), 25);

    // Complete cleanly afterward — zero punishment means still 100% Mastered!
    for action in [
        "play_land",
        "tap_land_for_mana",
        "cast_spell",
        "pass_priority",
    ] {
        let _ = session.submit_action(action).expect("step advance");
    }

    let m = &session.mastery_summary().per_lesson[0];
    assert_eq!(m.undos_performed, 25);
    assert_eq!(m.mastery_score_pct, 100);
    assert_eq!(m.tier, MasteryTier::Mastered);
}

#[test]
fn undo_to_checkpoint_rewinds_across_lesson_boundaries() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    complete_lesson_cleanly(&mut session, CoachLessonKind::TurnStructure);

    let between_digest = session.state_digest();
    let cp_id = session.create_checkpoint("between_lessons");

    let _ = session
        .start_lesson(CoachLessonKind::StackAndPriority)
        .expect("start lesson 2");
    let _ = session
        .submit_action("inspect_stack")
        .expect("advance lesson 2 step 0");

    let outcome = session
        .undo_to_checkpoint(cp_id)
        .expect("checkpoint rewind must succeed");
    assert_eq!(outcome.restored_state_digest, between_digest);
    assert_eq!(
        session.active_lesson(),
        Some(CoachLessonKind::TurnStructure)
    );
    assert!(session.is_lesson_complete(CoachLessonKind::TurnStructure));
}

#[test]
fn auto_demonstrate_completes_step_and_remains_undoable() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    let _ = session
        .start_lesson(CoachLessonKind::CommanderTaxAndDamage)
        .expect("start lesson");

    let pre_digest = session.state_digest();
    let demo = session
        .auto_demonstrate_step()
        .expect("auto-demo must succeed");
    assert_eq!(demo.executed_action_id, "inspect_command_zone");
    assert!(!demo.lesson_complete);
    assert_eq!(session.current_step_index(), 1);
    assert_eq!(
        session.mastery_summary().per_lesson[3].demonstrated_steps,
        1
    );

    // Learner can rewind and try the demonstrated step independently.
    let undo = session
        .undo_to_checkpoint(demo.checkpoint_id)
        .expect("undo demo");
    assert_eq!(undo.restored_state_digest, pre_digest);
    assert_eq!(session.current_step_index(), 0);
    assert_eq!(
        session.mastery_summary().per_lesson[3].demonstrated_steps,
        0
    );
}

#[test]
fn hesitation_report_triggers_hint_past_threshold() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    let _ = session
        .start_lesson(CoachLessonKind::HsrPathMechanics)
        .expect("start lesson");

    // Below threshold stays quiet.
    let quiet = session
        .report_hesitation(3)
        .expect("hesitation check should succeed");
    assert!(quiet.is_none());

    // At/above threshold surfaces Nudge, next hesitation escalates to Highlight.
    let first = session
        .report_hesitation(15)
        .expect("hesitation assist")
        .expect("should emit hint");
    assert_eq!(first.tier, HintTier::Nudge);

    let second = session
        .report_hesitation(20)
        .expect("second hesitation assist")
        .expect("should escalate hint");
    assert_eq!(second.tier, HintTier::Highlight);
}

#[test]
fn live_guidance_level_switches_across_bridged_crates() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    session.set_guidance_level(GuidanceLevel::CoachOnDemand);
    assert_eq!(session.guidance_level(), GuidanceLevel::CoachOnDemand);
    assert_eq!(
        session.director().guidance_level(),
        GuidanceLevel::CoachOnDemand
    );
    assert_eq!(
        session.story_guidance().level(),
        StoryGuidanceLevel::MinimalReminders
    );
    assert!(session.interactive_session().tutorial_guidance_enabled());

    session.set_guidance_level(GuidanceLevel::Experienced);
    assert_eq!(
        session.story_guidance().level(),
        StoryGuidanceLevel::ExpertOff
    );
    assert!(!session.interactive_session().tutorial_guidance_enabled());
}

#[test]
fn typed_error_paths_fail_cleanly() {
    let mut session = TutorialCoachSession::new_default().expect("session init");

    assert!(matches!(
        session.submit_action("play_land"),
        Err(TutorialCoachError::NoActiveLesson)
    ));
    assert!(matches!(
        session.submit_action("   "),
        Err(TutorialCoachError::EmptyActionId)
    ));
    assert!(matches!(
        session.start_lesson_by_slug("unknown_lesson_slug"),
        Err(TutorialCoachError::UnknownLesson { .. })
    ));
    assert!(matches!(
        session.undo(),
        Err(TutorialCoachError::NoUndoCheckpoint)
    ));
    assert!(matches!(
        session.undo_to_checkpoint(999_999),
        Err(TutorialCoachError::InvalidCheckpointId {
            checkpoint_id: 999_999
        })
    ));

    complete_lesson_cleanly(&mut session, CoachLessonKind::TurnStructure);
    assert!(matches!(
        session.submit_action("play_land"),
        Err(TutorialCoachError::LessonAlreadyComplete {
            lesson: CoachLessonKind::TurnStructure
        })
    ));
}

#[test]
fn session_execution_and_snapshots_are_deterministic() {
    let mut a = TutorialCoachSession::new(42, GuidanceLevel::HandHeld).expect("session a");
    let mut b = TutorialCoachSession::new(42, GuidanceLevel::HandHeld).expect("session b");

    for kind in [
        CoachLessonKind::TurnStructure,
        CoachLessonKind::StackAndPriority,
    ] {
        complete_lesson_cleanly(&mut a, kind);
        complete_lesson_cleanly(&mut b, kind);
    }

    assert_eq!(a.state_digest(), b.state_digest());
    assert_eq!(
        a.snapshot_json().expect("json a"),
        b.snapshot_json().expect("json b")
    );
}

#[test]
fn save_profile_sync_roundtrips_with_verified_checksum() {
    let mut session = TutorialCoachSession::new_default().expect("session init");
    complete_lesson_cleanly(&mut session, CoachLessonKind::TurnStructure);
    complete_lesson_cleanly(&mut session, CoachLessonKind::HsrPathMechanics);

    let checksum = session.sync_profile_save().expect("save sync");
    assert_ne!(checksum, 0);

    let mut profile = session.profile().clone();
    let encoded = profile.encode_bytes().expect("encode profile");
    let verified = SaveProfileV1::decode_and_verify(&encoded).expect("decode and verify");
    assert!(
        verified
            .tutorial
            .completed_lesson_ids
            .contains("turn_structure")
    );
    assert!(
        verified
            .tutorial
            .completed_lesson_ids
            .contains("hsr_path_mechanics")
    );
    assert!(!verified.tutorial.onboarding_complete);
}

#[test]
fn showcase_report_and_json_verify_all_invariants_deterministically() {
    let report_a = run_tutorial_campaign_coach_showcase();
    let report_b = run_tutorial_campaign_coach_showcase();
    assert_eq!(report_a, report_b);

    assert_eq!(report_a.lessons_completed, 5);
    assert_eq!(report_a.total_steps_completed, 20);
    assert!(report_a.hint_escalation_verified);
    assert!(report_a.undo_parity_verified);
    assert!(report_a.save_profile_verified);
    assert!(report_a.mastery.all_lessons_complete);
    assert_ne!(report_a.save_checksum_fnv1a64, 0);
    assert_ne!(report_a.report_digest, 0);
    assert_eq!(report_a.lesson_outcomes.len(), 5);

    let json = run_tutorial_campaign_coach_showcase_json().expect("showcase json");
    let decoded: TutorialCampaignCoachReport =
        serde_json::from_str(&json).expect("deserialize report json");
    assert_eq!(decoded, report_a);
}
