//! G140 audit regression tests for `ef-interactive-tutorial-flow`.
//!
//! Covers bounded undo history growth, pure-ASCII and spoiler-safe chapter
//! copy, mistake/undo ASCII hygiene, out-of-bounds save step clamping, and
//! non-target combat preview safety.

#![forbid(unsafe_code)]

use ef_interactive_tutorial_flow::engine::MAX_UNDO_STACK_LEN;
use ef_interactive_tutorial_flow::showcase::canonical_chapter_commands;
use ef_interactive_tutorial_flow::{
    InteractiveTutorialEngine, PlayerStepCommand, StepOutcome, TutorialChapterId, TutorialError,
    TutorialProgressSave, ordered_chapter_specs,
};

fn gated_token() -> String {
    const ENC: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    ENC.iter().map(|b| char::from(b ^ 0x5a)).collect::<String>()
}

fn assert_clean_text(label: &str, text: &str, forbidden: &str) {
    assert!(text.is_ascii(), "non-ASCII text found in {label}: {text:?}");
    let lower = text.to_ascii_lowercase();
    assert!(
        !lower.contains(forbidden),
        "gated spoiler token found in {label}"
    );
}

#[test]
fn undo_stack_is_bounded_under_repeated_mistakes() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = engine
        .start_chapter(TutorialChapterId::LandsManaCasting)
        .expect("start chapter 1");

    let iterations = MAX_UNDO_STACK_LEN + 25;
    for _ in 0..iterations {
        let outcome = engine
            .submit_command(PlayerStepCommand::CastSpell {
                card_id: "trail_scout".to_owned(),
                target: None,
            })
            .expect("mistake pause");
        assert!(matches!(outcome, StepOutcome::MistakePaused { .. }));
        assert!(engine.undo_depth() <= MAX_UNDO_STACK_LEN);
    }
    assert_eq!(engine.undo_depth(), MAX_UNDO_STACK_LEN);

    for _ in 0..MAX_UNDO_STACK_LEN {
        let undone = engine.undo_last_step().expect("undo checkpoint");
        assert!(matches!(undone, StepOutcome::Undone { .. }));
    }
    assert_eq!(engine.undo_depth(), 0);
    assert!(matches!(
        engine.undo_last_step(),
        Err(TutorialError::NothingToUndo)
    ));
}

#[test]
fn chapter_specs_and_titles_are_strictly_ascii_and_spoiler_free() {
    let forbidden = gated_token();

    for spec in ordered_chapter_specs() {
        assert_clean_text("chapter.title", spec.id.title(), &forbidden);
        assert_clean_text("chapter.subtitle", spec.id.subtitle(), &forbidden);
        assert_clean_text(
            "completion.headline",
            &spec.completion_message.headline,
            &forbidden,
        );
        assert_clean_text("completion.body", &spec.completion_message.body, &forbidden);
        for step in &spec.steps {
            assert_clean_text("step.id", &step.id, &forbidden);
            assert_clean_text("step.title", &step.title, &forbidden);
            assert_clean_text("step.prompt.headline", &step.prompt.headline, &forbidden);
            assert_clean_text("step.prompt.body", &step.prompt.body, &forbidden);
            if let Some(cr) = &step.cr_reference {
                assert_clean_text("step.cr_reference", cr, &forbidden);
            }
            for hint in &step.hints {
                assert_clean_text("step.hint", hint, &forbidden);
            }
            for ev in &step.opponent_follow_up {
                assert_clean_text("opponent.description", &ev.description, &forbidden);
            }
        }
    }
}

#[test]
fn mistake_explanations_and_undo_messages_are_pure_ascii() {
    let forbidden = gated_token();
    let mut engine = InteractiveTutorialEngine::new();
    let _ = engine
        .start_chapter(TutorialChapterId::LandsManaCasting)
        .expect("start ch1");

    let mistake_1 = engine
        .submit_command(PlayerStepCommand::CastSpell {
            card_id: "trail_scout".to_owned(),
            target: None,
        })
        .expect("mistake 1");
    if let StepOutcome::MistakePaused { explanation, .. } = mistake_1 {
        assert_clean_text("c1.cast_before_land", &explanation, &forbidden);
    } else {
        panic!("expected MistakePaused");
    }

    let undone = engine.undo_last_step().expect("undo ch1");
    if let StepOutcome::Undone { message, .. } = undone {
        assert_clean_text("undo.message", &message, &forbidden);
    } else {
        panic!("expected Undone");
    }

    // Advance through chapter 1 and check chapter 2 deathtouch/flying explanations.
    for cmd in canonical_chapter_commands(TutorialChapterId::LandsManaCasting) {
        let _ = engine.submit_command(cmd).expect("ch1 step");
    }
    let _ = engine
        .start_chapter(TutorialChapterId::CombatBlockingKeywords)
        .expect("start ch2");

    let dt_mistake = engine
        .submit_command(PlayerStepCommand::DeclareAttackers {
            attacker_ids: vec!["express_guard".to_owned()],
        })
        .expect("deathtouch mistake");
    if let StepOutcome::MistakePaused { explanation, .. } = dt_mistake {
        assert_clean_text("c2.blind_deathtouch_attack", &explanation, &forbidden);
    } else {
        panic!("expected MistakePaused");
    }

    // Non-target combat preview with unknown ids must not panic.
    let preview = engine
        .submit_command(PlayerStepCommand::InspectCombatPreview {
            attacker_id: "nonexistent_attacker".to_owned(),
            blocker_id: Some("nonexistent_blocker".to_owned()),
        })
        .expect("preview unknown");
    assert!(matches!(preview, StepOutcome::PreviewUpdated { .. }));
}

#[test]
fn from_save_clamps_out_of_bounds_step_index_safely() {
    let mut save = TutorialProgressSave::new();
    save.active_chapter = Some(TutorialChapterId::LandsManaCasting);
    save.active_step_index = usize::MAX;

    let mut engine = InteractiveTutorialEngine::from_save(save);
    let spec = ordered_chapter_specs()
        .into_iter()
        .find(|s| s.id == TutorialChapterId::LandsManaCasting)
        .expect("ch1 spec");
    assert_eq!(engine.current_step_index(), spec.steps.len());
    assert!(engine.current_step_spec().is_none());
    assert!(engine.current_spotlight().is_none());
    assert!(engine.current_prompt().is_some());
    assert!(matches!(
        engine.submit_command(PlayerStepCommand::PassTurn),
        Ok(StepOutcome::NoOp { .. })
    ));
}
