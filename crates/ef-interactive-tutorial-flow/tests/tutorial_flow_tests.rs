//! Comprehensive tests for the 5-chapter hand-holding interactive tutorial engine.

use std::collections::BTreeSet;

use ef_interactive_tutorial_flow::{
    HintTier, InteractiveTutorialEngine, NarratorPersona, PlayerStepCommand, PulseHint,
    StepOutcome, TutorialChapterId, TutorialError, TutorialPhase,
    chapters::{SAMPLE_STARTER_DECKLIST, ordered_chapter_specs},
    engine::UNDO_BUTTON_WIDGET_ID,
    showcase::{canonical_chapter_commands, showcase_interactive_tutorial},
    showcase_interactive_tutorial_json,
};

fn run_chapter(engine: &mut InteractiveTutorialEngine, chapter: TutorialChapterId) -> StepOutcome {
    let _ = engine
        .start_chapter(chapter)
        .expect("chapter should be unlocked");
    let cmds = canonical_chapter_commands(chapter);
    let mut last = StepOutcome::NoOp {
        reason: "no commands".to_owned(),
    };
    for cmd in cmds {
        last = engine.submit_command(cmd).expect("command should succeed");
    }
    last
}

#[test]
fn initial_state_unlocks_only_chapter_one() {
    let engine = InteractiveTutorialEngine::new();
    let summaries = engine.available_chapters();
    assert_eq!(summaries.len(), 5);
    assert!(summaries[0].unlocked);
    assert!(!summaries[0].completed);
    for row in &summaries[1..] {
        assert!(!row.unlocked, "expected {} to start locked", row.title);
        assert!(!row.completed);
    }
    assert_eq!(engine.progress_save().completion_percent(), 0);
}

#[test]
fn locked_chapter_cannot_be_started_early() {
    let mut engine = InteractiveTutorialEngine::new();
    for ch in &TutorialChapterId::ALL[1..] {
        let err = engine.start_chapter(*ch).unwrap_err();
        assert_eq!(err, TutorialError::ChapterLocked(*ch));
    }
}

#[test]
fn chapter_1_completes_and_fires_scripted_opponent_turn() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = engine
        .start_chapter(TutorialChapterId::LandsManaCasting)
        .unwrap();

    let cmds = canonical_chapter_commands(TutorialChapterId::LandsManaCasting);
    let mut saw_opponent_turn = false;
    let mut last = None;
    for cmd in cmds {
        let outcome = engine.submit_command(cmd).unwrap();
        if let StepOutcome::Advanced {
            opponent_events, ..
        } = &outcome
            && !opponent_events.is_empty()
        {
            saw_opponent_turn = true;
            assert!(
                opponent_events
                    .iter()
                    .any(|e| e.stack_spell.as_deref() == Some("Voidranger Reaver"))
            );
        }
        last = Some(outcome);
    }
    assert!(saw_opponent_turn);
    assert!(matches!(
        last,
        Some(StepOutcome::Advanced {
            chapter_completed: true,
            next_chapter_unlocked: Some(TutorialChapterId::CombatBlockingKeywords),
            ..
        })
    ));
    assert!(
        engine
            .current_board()
            .player_battlefield
            .iter()
            .any(|c| c.instance_id == "trail_scout")
    );
    assert_eq!(engine.current_board().turn, 2);
}

#[test]
fn chapter_2_completes_with_keywords_and_lethal_previews() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = run_chapter(&mut engine, TutorialChapterId::LandsManaCasting);
    let outcome = run_chapter(&mut engine, TutorialChapterId::CombatBlockingKeywords);
    assert!(matches!(
        outcome,
        StepOutcome::Advanced {
            chapter_completed: true,
            next_chapter_unlocked: Some(TutorialChapterId::InstantSpeedStack),
            ..
        }
    ));
    assert_eq!(engine.current_board().opponent_life, 2);
    assert_eq!(engine.current_board().player_life, 23);
    assert!(
        !engine
            .current_board()
            .opponent_battlefield
            .iter()
            .any(|c| c.instance_id == "dusk_glider")
    );
}

#[test]
fn chapter_3_completes_counterspell_and_fizzle_on_lifo_stack() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = run_chapter(&mut engine, TutorialChapterId::LandsManaCasting);
    let _ = run_chapter(&mut engine, TutorialChapterId::CombatBlockingKeywords);
    let outcome = run_chapter(&mut engine, TutorialChapterId::InstantSpeedStack);
    assert!(matches!(
        outcome,
        StepOutcome::Advanced {
            chapter_completed: true,
            next_chapter_unlocked: Some(TutorialChapterId::CommanderCommandZone),
            ..
        }
    ));
    assert!(engine.current_board().stack.is_empty());
    assert!(
        engine
            .current_board()
            .graveyard
            .iter()
            .any(|n| n == "Negate Spark")
    );
    assert!(
        engine
            .current_board()
            .graveyard
            .iter()
            .any(|n| n == "Phase Shift")
    );
}

#[test]
fn chapter_4_completes_commander_tax_replacement_and_21_damage() {
    let mut engine = InteractiveTutorialEngine::new();
    for ch in &TutorialChapterId::ALL[..3] {
        let _ = run_chapter(&mut engine, *ch);
    }
    let outcome = run_chapter(&mut engine, TutorialChapterId::CommanderCommandZone);
    assert!(matches!(
        outcome,
        StepOutcome::Advanced {
            chapter_completed: true,
            next_chapter_unlocked: Some(TutorialChapterId::DeckbuildingImportsRule0),
            ..
        }
    ));
    assert_eq!(engine.current_board().commander_tax, 4);
    assert_eq!(engine.current_board().commander_damage_dealt, 21);
    assert_eq!(engine.current_board().player_mana_available, 0);
}

#[test]
fn chapter_5_imports_decklist_fixes_violations_and_enables_rule0() {
    let mut engine = InteractiveTutorialEngine::new();
    for ch in &TutorialChapterId::ALL[..4] {
        let _ = run_chapter(&mut engine, *ch);
    }
    let outcome = run_chapter(&mut engine, TutorialChapterId::DeckbuildingImportsRule0);
    assert!(matches!(
        outcome,
        StepOutcome::Advanced {
            chapter_completed: true,
            next_chapter_unlocked: None,
            ..
        }
    ));
    assert!(engine.current_board().rule0_override_enabled);
    assert!(engine.current_board().rule0_note.is_some());
    assert!(engine.current_board().imported_deck_format.is_some());
    assert!(
        engine
            .current_board()
            .deck_issues
            .iter()
            .all(|i| i.resolved)
    );
    assert!(engine.progress_save().all_completed());
    assert_eq!(engine.progress_save().completion_percent(), 100);
}

#[test]
fn full_campaign_unlocks_sequentially_and_supports_replay() {
    let mut engine = InteractiveTutorialEngine::new();
    for ch in TutorialChapterId::ALL {
        let _ = run_chapter(&mut engine, ch);
    }
    assert!(engine.progress_save().all_completed());

    // Replay Chapter 1 and verify completion counter increments without relocking later chapters.
    let replay_prompt = engine
        .replay_chapter(TutorialChapterId::LandsManaCasting)
        .unwrap();
    assert_eq!(replay_prompt.speaker, NarratorPersona::Himeko);
    for cmd in canonical_chapter_commands(TutorialChapterId::LandsManaCasting) {
        let _ = engine.submit_command(cmd).unwrap();
    }
    let ch1 = engine
        .available_chapters()
        .into_iter()
        .find(|r| r.id == TutorialChapterId::LandsManaCasting)
        .unwrap();
    assert_eq!(ch1.completions, 2);
    assert!(engine.progress_save().all_completed());
}

#[test]
fn mistake_cast_before_land_pauses_and_recovers_with_undo() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = engine
        .start_chapter(TutorialChapterId::LandsManaCasting)
        .unwrap();

    let pause = engine
        .submit_command(PlayerStepCommand::CastSpell {
            card_id: "trail_scout".to_owned(),
            target: None,
        })
        .unwrap();
    match pause {
        StepOutcome::MistakePaused {
            mistake_kind,
            undo_available,
            undo_widget_id,
            current_hint_tier,
            ..
        } => {
            assert_eq!(mistake_kind, "cast_before_land");
            assert!(undo_available);
            assert_eq!(undo_widget_id, UNDO_BUTTON_WIDGET_ID);
            assert_eq!(current_hint_tier, HintTier::Nudge);
        }
        other => panic!("expected MistakePaused, got {other:?}"),
    }
    // Spotlight redirects urgently to Undo button while paused.
    let spotlight = engine.current_spotlight().unwrap();
    assert_eq!(spotlight.target_widget_id, UNDO_BUTTON_WIDGET_ID);
    assert_eq!(spotlight.pulse_hint, PulseHint::Recovery);

    let undone = engine
        .submit_command(PlayerStepCommand::UndoLastStep)
        .unwrap();
    assert!(matches!(
        undone,
        StepOutcome::Undone {
            restored_step_index: 0,
            ..
        }
    ));
    assert!(engine.active_mistake().is_none());
    assert_eq!(engine.progress_save().mistakes_total, 1);
    assert_eq!(engine.progress_save().undos_total, 1);
}

#[test]
fn mistake_unaffordable_spell_in_chapter_1() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = engine
        .start_chapter(TutorialChapterId::LandsManaCasting)
        .unwrap();
    for cmd in canonical_chapter_commands(TutorialChapterId::LandsManaCasting)
        .into_iter()
        .take(3)
    {
        let _ = engine.submit_command(cmd).unwrap();
    }
    let outcome = engine
        .submit_command(PlayerStepCommand::CastSpell {
            card_id: "star_archive".to_owned(),
            target: None,
        })
        .unwrap();
    assert!(matches!(
        outcome,
        StepOutcome::MistakePaused {
            mistake_kind,
            ..
        } if mistake_kind == "cannot_afford_spell"
    ));
}

#[test]
fn mistake_attacking_into_deathtouch_pauses_and_warns() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = run_chapter(&mut engine, TutorialChapterId::LandsManaCasting);
    let _ = engine
        .start_chapter(TutorialChapterId::CombatBlockingKeywords)
        .unwrap();

    let outcome = engine
        .submit_command(PlayerStepCommand::DeclareAttackers {
            attacker_ids: vec!["express_guard".to_owned()],
        })
        .unwrap();
    match outcome {
        StepOutcome::MistakePaused {
            mistake_kind,
            explanation,
            ..
        } => {
            assert_eq!(mistake_kind, "blind_deathtouch_attack");
            assert!(explanation.contains("Deathtouch"));
        }
        other => panic!("expected MistakePaused, got {other:?}"),
    }
    let _ = engine.undo_last_step().unwrap();
    assert_eq!(engine.current_step_id(), Some("c2_inspect_deathtouch"));
}

#[test]
fn mistake_ground_blocker_against_flying_pauses() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = run_chapter(&mut engine, TutorialChapterId::LandsManaCasting);
    let _ = engine
        .start_chapter(TutorialChapterId::CombatBlockingKeywords)
        .unwrap();
    for cmd in canonical_chapter_commands(TutorialChapterId::CombatBlockingKeywords)
        .into_iter()
        .take(2)
    {
        let _ = engine.submit_command(cmd).unwrap();
    }
    let outcome = engine
        .submit_command(PlayerStepCommand::AssignBlocker {
            blocker_id: "express_guard".to_owned(),
            attacker_id: "dusk_glider".to_owned(),
        })
        .unwrap();
    assert!(matches!(
        outcome,
        StepOutcome::MistakePaused {
            mistake_kind,
            ..
        } if mistake_kind == "illegal_ground_blocker"
    ));
}

#[test]
fn mistake_passing_priority_on_stack_pauses_and_recovers() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = run_chapter(&mut engine, TutorialChapterId::LandsManaCasting);
    let _ = run_chapter(&mut engine, TutorialChapterId::CombatBlockingKeywords);
    let _ = engine
        .start_chapter(TutorialChapterId::InstantSpeedStack)
        .unwrap();
    let _ = engine.submit_command(PlayerStepCommand::PassTurn).unwrap();
    assert_eq!(engine.current_board().stack.len(), 1);
    assert_eq!(engine.current_board().phase, TutorialPhase::StackResponse);

    let outcome = engine
        .submit_command(PlayerStepCommand::PassPriority)
        .unwrap();
    assert!(matches!(
        outcome,
        StepOutcome::MistakePaused {
            mistake_kind,
            ..
        } if mistake_kind == "let_removal_resolve"
    ));
    let _ = engine.undo_last_step().unwrap();
    assert_eq!(engine.current_board().stack.len(), 1);
}

#[test]
fn mistake_declining_command_zone_replacement_pauses() {
    let mut engine = InteractiveTutorialEngine::new();
    for ch in &TutorialChapterId::ALL[..3] {
        let _ = run_chapter(&mut engine, *ch);
    }
    let _ = engine
        .start_chapter(TutorialChapterId::CommanderCommandZone)
        .unwrap();
    for cmd in canonical_chapter_commands(TutorialChapterId::CommanderCommandZone)
        .into_iter()
        .take(2)
    {
        let _ = engine.submit_command(cmd).unwrap();
    }
    assert_eq!(
        engine.current_board().phase,
        TutorialPhase::CommandZoneChoice
    );
    let outcome = engine
        .submit_command(PlayerStepCommand::ChooseCommandZoneReplacement {
            return_to_command_zone: false,
        })
        .unwrap();
    assert!(matches!(
        outcome,
        StepOutcome::MistakePaused {
            mistake_kind,
            ..
        } if mistake_kind == "commander_left_in_graveyard"
    ));
    let _ = engine.undo_last_step().unwrap();
    let _ = engine
        .submit_command(PlayerStepCommand::ChooseCommandZoneReplacement {
            return_to_command_zone: true,
        })
        .unwrap();
    assert!(
        engine
            .current_board()
            .command_zone
            .iter()
            .any(|c| c.instance_id == "cmd_astral_captain")
    );
}

#[test]
fn mistake_chapter_5_empty_import_premature_verify_and_empty_note() {
    let mut engine = InteractiveTutorialEngine::new();
    for ch in &TutorialChapterId::ALL[..4] {
        let _ = run_chapter(&mut engine, *ch);
    }
    let _ = engine
        .start_chapter(TutorialChapterId::DeckbuildingImportsRule0)
        .unwrap();

    let empty = engine
        .submit_command(PlayerStepCommand::ImportDecklist {
            raw_text: "   ".to_owned(),
        })
        .unwrap();
    assert!(matches!(
        empty,
        StepOutcome::MistakePaused { mistake_kind, .. } if mistake_kind == "invalid_decklist_import"
    ));
    let _ = engine.undo_last_step().unwrap();

    let _ = engine
        .submit_command(PlayerStepCommand::ImportDecklist {
            raw_text: SAMPLE_STARTER_DECKLIST.to_owned(),
        })
        .unwrap();
    let premature = engine
        .submit_command(PlayerStepCommand::VerifyDeckReady)
        .unwrap();
    assert!(matches!(
        premature,
        StepOutcome::MistakePaused { mistake_kind, .. } if mistake_kind == "unresolved_color_identity"
    ));
    let _ = engine.undo_last_step().unwrap();

    let _ = engine
        .submit_command(PlayerStepCommand::ReplaceDeckCard {
            old_card: "Swords to Plowshares".to_owned(),
            new_card: "Lightning Bolt".to_owned(),
        })
        .unwrap();
    let _ = engine
        .submit_command(PlayerStepCommand::RemoveDeckCard {
            card_name: "Primeval Titan".to_owned(),
        })
        .unwrap();
    let blank_note = engine
        .submit_command(PlayerStepCommand::EnableRule0Override {
            note: "  ".to_owned(),
        })
        .unwrap();
    assert!(matches!(
        blank_note,
        StepOutcome::MistakePaused { mistake_kind, .. } if mistake_kind == "empty_rule0_note"
    ));
}

#[test]
fn three_tier_hint_escalation_clamps_at_show_exact_click() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = engine
        .start_chapter(TutorialChapterId::LandsManaCasting)
        .unwrap();

    let h1 = engine.request_hint().unwrap();
    assert_eq!(h1.tier, HintTier::Nudge);
    assert_eq!(h1.spotlight.pulse_hint, PulseHint::Gentle);

    let h2 = engine.request_hint().unwrap();
    assert_eq!(h2.tier, HintTier::Specific);
    assert_eq!(h2.spotlight.pulse_hint, PulseHint::Attention);

    let h3 = match engine
        .submit_command(PlayerStepCommand::RequestHint)
        .unwrap()
    {
        StepOutcome::HintIssued {
            hint,
            total_hints_used_in_chapter,
        } => {
            assert_eq!(total_hints_used_in_chapter, 3);
            hint
        }
        other => panic!("expected HintIssued, got {other:?}"),
    };
    assert_eq!(h3.tier, HintTier::ShowExactClick);
    assert_eq!(h3.spotlight.pulse_hint, PulseHint::ExactClick);
    assert_eq!(h3.spotlight.target_widget_id, "hand.card.island_1");

    // Further requests stay clamped at ShowExactClick.
    let h4 = engine.request_hint().unwrap();
    assert_eq!(h4.tier, HintTier::ShowExactClick);
    assert_eq!(engine.progress_save().hints_used_total, 4);
}

#[test]
fn hint_tier_resets_when_advancing_to_next_step() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = engine
        .start_chapter(TutorialChapterId::LandsManaCasting)
        .unwrap();
    let _ = engine.request_hint().unwrap();
    let _ = engine.request_hint().unwrap();
    let _ = engine.request_hint().unwrap();
    assert_eq!(engine.current_hint_tier(), HintTier::ShowExactClick);

    let _ = engine
        .submit_command(PlayerStepCommand::PlayLand {
            card_id: "island_1".to_owned(),
        })
        .unwrap();
    assert_eq!(engine.current_hint_tier(), HintTier::Nudge);
    assert_eq!(engine.request_hint().unwrap().tier, HintTier::Nudge);
}

#[test]
fn repeated_mistakes_escalate_hint_tier() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = engine
        .start_chapter(TutorialChapterId::LandsManaCasting)
        .unwrap();
    let m1 = engine
        .submit_command(PlayerStepCommand::CastSpell {
            card_id: "trail_scout".to_owned(),
            target: None,
        })
        .unwrap();
    let m2 = engine.submit_command(PlayerStepCommand::PassTurn).unwrap();
    let m3 = engine
        .submit_command(PlayerStepCommand::CastSpell {
            card_id: "trail_scout".to_owned(),
            target: None,
        })
        .unwrap();

    let tier = |o: StepOutcome| match o {
        StepOutcome::MistakePaused {
            current_hint_tier, ..
        } => current_hint_tier,
        other => panic!("expected MistakePaused, got {other:?}"),
    };
    assert_eq!(tier(m1), HintTier::Nudge);
    assert_eq!(tier(m2), HintTier::Specific);
    assert_eq!(tier(m3), HintTier::ShowExactClick);
}

#[test]
fn every_step_in_all_five_chapters_emits_valid_spotlight() {
    let specs = ordered_chapter_specs();
    assert_eq!(specs.len(), 5);
    for spec in specs {
        assert!(spec.steps.len() >= 5, "chapter {} too short", spec.id);
        for step in spec.steps {
            assert!(!step.id.is_empty());
            assert!(!step.spotlight.target_widget_id.trim().is_empty());
            assert!(step.hints.iter().all(|h| !h.trim().is_empty()));
        }
    }
}

#[test]
fn all_three_narrators_appear_and_are_spoiler_safe() {
    let mut seen = BTreeSet::new();
    for spec in ordered_chapter_specs() {
        seen.insert(spec.completion_message.speaker);
        for step in spec.steps {
            seen.insert(step.prompt.speaker);
            assert!(matches!(
                step.prompt.speaker,
                NarratorPersona::DanHeng | NarratorPersona::Himeko | NarratorPersona::Stelle
            ));
            let combined = format!(
                "{} {} {}",
                step.prompt.headline,
                step.prompt.body,
                step.hints.join(" ")
            )
            .to_lowercase();
            assert!(!combined.contains("amphoreus"));
            assert!(!combined.contains("iron tomb"));
        }
    }
    assert!(seen.contains(&NarratorPersona::DanHeng));
    assert!(seen.contains(&NarratorPersona::Himeko));
    assert!(seen.contains(&NarratorPersona::Stelle));
}

#[test]
fn undo_after_valid_step_restores_prior_board_state() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = engine
        .start_chapter(TutorialChapterId::LandsManaCasting)
        .unwrap();
    let _ = engine
        .submit_command(PlayerStepCommand::PlayLand {
            card_id: "island_1".to_owned(),
        })
        .unwrap();
    let _ = engine
        .submit_command(PlayerStepCommand::TapManaSource {
            card_id: "island_1".to_owned(),
        })
        .unwrap();
    assert_eq!(engine.current_board().player_mana_available, 1);
    assert_eq!(engine.current_step_index(), 2);

    let _ = engine.undo_last_step().unwrap();
    assert_eq!(engine.current_board().player_mana_available, 0);
    assert_eq!(engine.current_step_index(), 1);
}

#[test]
fn undo_without_checkpoint_returns_nothing_to_undo() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = engine
        .start_chapter(TutorialChapterId::LandsManaCasting)
        .unwrap();
    assert_eq!(engine.undo_depth(), 0);
    assert_eq!(
        engine.undo_last_step().unwrap_err(),
        TutorialError::NothingToUndo
    );
}

#[test]
fn non_destructive_combat_preview_computes_keywords() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = run_chapter(&mut engine, TutorialChapterId::LandsManaCasting);
    let _ = engine
        .start_chapter(TutorialChapterId::CombatBlockingKeywords)
        .unwrap();

    // Inspect Trample vs Moss Wall without advancing step 0.
    let res = engine
        .submit_command(PlayerStepCommand::InspectCombatPreview {
            attacker_id: "trail_behemoth".to_owned(),
            blocker_id: Some("moss_wall".to_owned()),
        })
        .unwrap();
    match res {
        StepOutcome::PreviewUpdated { preview, .. } => {
            assert_eq!(preview.excess_trample_damage, 3);
            assert_eq!(preview.outcome_tag, "attacker_survives_blocker_dies");
        }
        other => panic!("expected PreviewUpdated, got {other:?}"),
    }
    assert_eq!(engine.current_step_index(), 0);

    // Inspect Lifelink unblocked.
    let res2 = engine
        .submit_command(PlayerStepCommand::InspectCombatPreview {
            attacker_id: "star_kite".to_owned(),
            blocker_id: None,
        })
        .unwrap();
    match res2 {
        StepOutcome::PreviewUpdated { preview, .. } => {
            assert_eq!(preview.life_gained_from_lifelink, 3);
            assert_eq!(preview.outcome_tag, "unblocked_lethal");
        }
        other => panic!("expected PreviewUpdated, got {other:?}"),
    }
}

#[test]
fn skip_resume_and_save_json_round_trip() {
    let mut engine = InteractiveTutorialEngine::new();
    let _ = run_chapter(&mut engine, TutorialChapterId::LandsManaCasting);
    let _ = engine
        .start_chapter(TutorialChapterId::CombatBlockingKeywords)
        .unwrap();
    let _ = engine.request_hint().unwrap();
    let _ = engine
        .submit_command(PlayerStepCommand::InspectCombatPreview {
            attacker_id: "express_guard".to_owned(),
            blocker_id: Some("mire_viper".to_owned()),
        })
        .unwrap();
    engine.skip_tutorial();
    assert!(engine.is_skipped());

    let json = engine.save_json().unwrap();
    let mut restored = InteractiveTutorialEngine::load_save_json(&json).unwrap();
    assert!(restored.is_skipped());
    assert!(
        restored
            .progress_save()
            .is_chapter_completed(TutorialChapterId::LandsManaCasting)
    );
    assert!(
        restored
            .progress_save()
            .is_chapter_unlocked(TutorialChapterId::CombatBlockingKeywords)
    );
    assert_eq!(
        restored.current_chapter(),
        Some(TutorialChapterId::CombatBlockingKeywords)
    );
    assert_eq!(restored.current_step_index(), 1);
    assert_eq!(restored.progress_save().hints_used_total, 1);

    restored.resume_tutorial();
    assert!(!restored.is_skipped());
}

#[test]
fn deterministic_digest_matches_across_independent_runs() {
    let mut a = InteractiveTutorialEngine::new();
    let mut b = InteractiveTutorialEngine::new();
    let initial_a = a.deterministic_digest();
    assert_eq!(initial_a, b.deterministic_digest());

    for ch in TutorialChapterId::ALL {
        let _ = run_chapter(&mut a, ch);
        let _ = run_chapter(&mut b, ch);
    }
    let final_a = a.deterministic_digest();
    let final_b = b.deterministic_digest();
    assert_eq!(final_a, final_b);
    assert_ne!(initial_a, final_a);
}

#[test]
fn showcase_helper_and_json_report_all_checks_green() {
    let report = showcase_interactive_tutorial();
    assert_eq!(report.chapters_completed, 5);
    assert_eq!(report.completion_percent, 100);
    assert!(report.mistake_undo_verified);
    assert!(report.save_round_trip_verified);
    assert_eq!(
        report.hint_tiers_observed,
        vec![
            HintTier::Nudge,
            HintTier::Specific,
            HintTier::ShowExactClick,
        ]
    );
    assert!(report.chapter_results.iter().all(|r| r.completed));
    assert_eq!(report.digest.len(), 16);

    let json = showcase_interactive_tutorial_json();
    assert!(json.contains("\"chapters_completed\": 5"));
    assert!(json.contains("\"mistake_undo_verified\": true"));
}
