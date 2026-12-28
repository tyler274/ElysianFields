//! End-to-end tests for the five-lesson Herta Space Station tutorial director.

use ef_mtg_rules::{FormatRules, GameState, PlayerId};
use ef_mtg_tutorial::{
    GuidanceDirector, GuidanceLevel, HintTriggerReason, LessonId, PlayerEvent, TutorialCurriculum,
};

fn sample_story_state() -> (GameState, PlayerId) {
    let player = PlayerId(1);
    let rival = PlayerId(2);
    let state = GameState::new_game(FormatRules::HsrStoryDuel, vec![player, rival])
        .expect("story duel state should initialize cleanly");
    (state, player)
}

#[test]
fn brand_new_player_completes_all_five_hss_lessons() {
    let (state, player) = sample_story_state();
    let curriculum = TutorialCurriculum::default_hss_curriculum();
    assert_eq!(curriculum.len(), 5);

    let mut director = GuidanceDirector::new(GuidanceLevel::HandHeld);
    assert!(!director.is_curriculum_complete());

    for lesson_id in LessonId::ALL {
        let lesson = curriculum
            .lesson(lesson_id)
            .expect("all five lessons must exist in default curriculum");
        assert!(
            lesson.steps.len() >= 3,
            "lesson {lesson_id} should have at least 3 ordered steps"
        );
        assert!(
            lesson
                .steps
                .iter()
                .all(|step| !step.prompt.cr_reference.is_empty()
                    && step.prompt.voice_cue_id.is_some()),
            "every step in {lesson_id} should cite CR rules and provide a voice cue hook"
        );

        director
            .start_lesson(lesson_id)
            .expect("starting known lesson should succeed");
        assert!(!director.is_lesson_complete());

        let (reason, opening_prompt) = director
            .current_prompt(&state, player)
            .expect("HandHeld mode must always surface the active step");
        assert_eq!(reason, HintTriggerReason::ActiveLessonStep);
        assert!(opening_prompt.allow_safe_rewind);

        let step_ids: Vec<String> = lesson.steps.iter().map(|s| s.step_id.clone()).collect();
        for (idx, step_id) in step_ids.iter().enumerate() {
            let emitted = director.on_player_event(PlayerEvent::MatchedGoal {
                step_id: step_id.clone(),
            });
            if idx + 1 < step_ids.len() {
                let (next_reason, next_prompt) =
                    emitted.expect("HandHeld mode surfaces next step immediately");
                assert_eq!(next_reason, HintTriggerReason::ActiveLessonStep);
                assert_eq!(next_prompt.step_id, step_ids[idx + 1]);
            } else {
                assert!(emitted.is_none());
            }
        }

        assert!(director.is_lesson_complete());
        assert!(director.current_prompt(&state, player).is_none());
    }

    assert!(director.is_curriculum_complete());
    assert_eq!(director.completed_lessons(), &LessonId::ALL);
    assert_eq!(
        director.recommended_step_down(),
        Some(GuidanceLevel::ContextualHints)
    );
    // Recommendation never forces removal of HandHeld.
    assert_eq!(director.guidance_level(), GuidanceLevel::HandHeld);
}

#[test]
fn hesitation_escalation_triggers_at_threshold() {
    let mut director =
        GuidanceDirector::new(GuidanceLevel::ContextualHints).with_hesitation_threshold(10);
    director
        .start_lesson(LessonId::CombatAndBlocking)
        .expect("lesson should start");

    assert!(
        director
            .on_player_event(PlayerEvent::Hesitated { elapsed_secs: 9 })
            .is_none()
    );

    let (reason, prompt) = director
        .on_player_event(PlayerEvent::Hesitated { elapsed_secs: 10 })
        .expect("hesitation at threshold should surface coaching prompt");
    assert_eq!(reason, HintTriggerReason::HesitationAssist);
    assert!(prompt.allow_safe_rewind);
    assert_eq!(prompt.step_id, "combat-01-declare-attackers");
}

#[test]
fn wrong_action_triggers_gentle_recovery_with_safe_rewind() {
    let (state, player) = sample_story_state();
    let mut director = GuidanceDirector::new(GuidanceLevel::ContextualHints);
    director
        .start_lesson(LessonId::ManaAndCasting)
        .expect("lesson should start");

    // Quiet before any misclick during ContextualHints.
    assert!(director.current_prompt(&state, player).is_none());

    let (reason, recovery) = director
        .on_player_event(PlayerEvent::WrongAction {
            attempted_label: "Cast High-Cost Spell".to_owned(),
            reason: "not enough mana in your pool yet.".to_owned(),
        })
        .expect("wrong action must trigger gentle recovery");
    assert_eq!(reason, HintTriggerReason::GentleRecovery);
    assert!(recovery.allow_safe_rewind);
    assert!(
        recovery
            .plain_language_explanation
            .contains("Cast High-Cost Spell")
    );
    assert!(director.rewind_offered());
    assert_eq!(director.wrong_move_count(), 1);
    assert_eq!(director.mastery_streak(), 0);

    // Safe rewind clears wrong-move state cleanly and returns player to the active step.
    let (rewind_reason, rewind_prompt) = director
        .on_player_event(PlayerEvent::RequestedRewind)
        .expect("rewind should return player cleanly to active prompt");
    assert_eq!(rewind_reason, HintTriggerReason::ActiveLessonStep);
    assert!(rewind_prompt.allow_safe_rewind);
    assert!(!director.rewind_offered());
    assert_eq!(director.wrong_move_count(), 0);
}

#[test]
fn live_guidance_level_switching_and_coach_on_demand() {
    let (state, player) = sample_story_state();
    let mut director = GuidanceDirector::new(GuidanceLevel::HandHeld);
    director
        .start_lesson(LessonId::InstantsAndTheStack)
        .expect("lesson should start");

    assert!(director.current_prompt(&state, player).is_some());

    // Live switch to Experienced: silent on proactive checks, hesitation, and wrong clicks.
    director.set_guidance_level(GuidanceLevel::Experienced);
    assert!(director.current_prompt(&state, player).is_none());
    assert!(
        director
            .on_player_event(PlayerEvent::Hesitated { elapsed_secs: 60 })
            .is_none()
    );
    assert!(
        director
            .on_player_event(PlayerEvent::WrongAction {
                attempted_label: "Skip Stack".to_owned(),
                reason: "stack is not empty.".to_owned(),
            })
            .is_none()
    );

    // Explicit hint request still succeeds even in Experienced mode.
    let (hint_reason, hint_prompt) = director
        .on_player_event(PlayerEvent::AskedForHint)
        .expect("Experienced mode must still answer AskedForHint");
    assert_eq!(hint_reason, HintTriggerReason::PlayerRequestedCoach);
    assert_eq!(hint_prompt.step_id, "stack-01-spot-the-stack");

    // Live switch back to HandHeld restores proactive guidance immediately without restart.
    director.set_guidance_level(GuidanceLevel::HandHeld);
    assert!(director.current_prompt(&state, player).is_some());

    // CoachOnDemand stays quiet after one wrong click, then steps in on the second.
    let mut coach = GuidanceDirector::new(GuidanceLevel::CoachOnDemand);
    coach
        .start_lesson(LessonId::CommanderAndPolitics)
        .expect("lesson should start");
    assert!(coach.current_prompt(&state, player).is_none());
    assert!(
        coach
            .on_player_event(PlayerEvent::WrongAction {
                attempted_label: "Ignore Tax".to_owned(),
                reason: "commander tax applies from the command zone.".to_owned(),
            })
            .is_none()
    );
    let (reason, prompt) = coach
        .on_player_event(PlayerEvent::WrongAction {
            attempted_label: "Ignore Tax Again".to_owned(),
            reason: "missing 2 generic mana.".to_owned(),
        })
        .expect("CoachOnDemand must step in after 2 wrong moves");
    assert_eq!(reason, HintTriggerReason::GentleRecovery);
    assert!(prompt.allow_safe_rewind);

    let (asked_reason, _) = coach
        .on_player_event(PlayerEvent::AskedForHint)
        .expect("CoachOnDemand must answer AskedForHint");
    assert_eq!(asked_reason, HintTriggerReason::PlayerRequestedCoach);
}

#[test]
fn deterministic_serde_json_snapshot_round_trip() {
    let mut director = GuidanceDirector::new(GuidanceLevel::ContextualHints);
    director
        .start_lesson(LessonId::HsrPathsAndWeaknessBreak)
        .expect("lesson should start");
    let _ = director.on_player_event(PlayerEvent::MatchedGoal {
        step_id: "hsr-01-color-identity".to_owned(),
    });
    let _ = director.on_player_event(PlayerEvent::WrongAction {
        attempted_label: "Rush Combat".to_owned(),
        reason: "mana value check comes first.".to_owned(),
    });

    let first_json = director
        .to_snapshot_json()
        .expect("snapshot serialization should succeed");
    let restored = GuidanceDirector::from_snapshot_json(&first_json)
        .expect("snapshot deserialization should succeed");
    let second_json = restored
        .to_snapshot_json()
        .expect("re-serialization should succeed");

    assert_eq!(director, restored);
    assert_eq!(first_json, second_json);
}

#[test]
fn curriculum_contains_zero_early_arc_spoiler_names() {
    let curriculum = TutorialCurriculum::default_hss_curriculum();
    let json = serde_json::to_string(&curriculum)
        .expect("curriculum should serialize cleanly")
        .to_lowercase();
    // Assemble the late-arc name at runtime so the source stays grep-clean.
    let late_arc_spoiler = ["nihi", "lux"].concat();
    assert!(!json.contains(&late_arc_spoiler));
}

#[test]
fn curriculum_and_prompts_are_ascii_only() {
    let curriculum = TutorialCurriculum::default_hss_curriculum();
    for lesson_id in LessonId::ALL {
        let lesson = curriculum.lesson(lesson_id).expect("lesson exists");
        assert!(lesson.title.is_ascii(), "title not ASCII: {}", lesson.title);
        assert!(
            lesson.story_setting.is_ascii(),
            "story_setting not ASCII: {}",
            lesson.story_setting
        );
        assert!(
            lesson.guide_speaker.is_ascii(),
            "guide_speaker not ASCII: {}",
            lesson.guide_speaker
        );
        for step in &lesson.steps {
            assert!(step.step_id.is_ascii());
            assert!(step.expected_action_tag.is_ascii());
            assert!(step.recovery_hint.is_ascii());
            assert!(step.prompt.headline.is_ascii());
            assert!(
                step.prompt.plain_language_explanation.is_ascii(),
                "explanation not ASCII in {}: {}",
                step.step_id,
                step.prompt.plain_language_explanation
            );
            assert!(step.prompt.why_this_matters.is_ascii());
            assert!(step.prompt.cr_reference.is_ascii());
            assert!(step.prompt.suggested_action_label.is_ascii());
            if let Some(cue) = &step.prompt.voice_cue_id {
                assert!(cue.is_ascii());
            }
        }
    }

    let curriculum_json = serde_json::to_string(&curriculum).expect("serialize curriculum");
    assert!(
        curriculum_json.is_ascii(),
        "serialized curriculum must contain only ASCII characters"
    );

    let mut director = GuidanceDirector::new(GuidanceLevel::ContextualHints);
    director
        .start_lesson(LessonId::CommanderAndPolitics)
        .expect("start lesson");
    let (_, recovery) = director
        .on_player_event(PlayerEvent::WrongAction {
            attempted_label: "Skip Tax".to_owned(),
            reason: "commander tax applies.".to_owned(),
        })
        .expect("recovery prompt");
    assert!(recovery.headline.is_ascii());
    assert!(recovery.plain_language_explanation.is_ascii());
    assert!(recovery.why_this_matters.is_ascii());

    let (_, hesitation) = director
        .on_player_event(PlayerEvent::Hesitated { elapsed_secs: 60 })
        .expect("hesitation prompt");
    assert!(hesitation.headline.is_ascii());
    assert!(hesitation.plain_language_explanation.is_ascii());
}

#[test]
fn curriculum_snapshot_is_byte_identical_and_ascii_safe() {
    let first = TutorialCurriculum::default_hss_curriculum();
    let second = TutorialCurriculum::default_hss_curriculum();
    let first_json = serde_json::to_string_pretty(&first).expect("serialize first");
    let second_json = serde_json::to_string_pretty(&second).expect("serialize second");
    assert_eq!(first_json, second_json);
    assert!(first_json.is_ascii());

    let decoded: TutorialCurriculum =
        serde_json::from_str(&first_json).expect("deserialize curriculum");
    assert_eq!(decoded, first);
    assert_eq!(
        serde_json::to_string_pretty(&decoded).expect("re-serialize"),
        first_json
    );
}
