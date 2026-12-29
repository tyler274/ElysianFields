//! End-to-end G62.4 QA gate covering:
//! 1. Multi-seed 4-player Commander Smart Bot soak across all 5 HSR personalities.
//! 2. Full 5-chapter automated new-player tutorial walkthrough with mistakes, undo, hints,
//!    spotlight directives, Chapter 5 Moxfield import + Rule-0 override, and save round-trip.
//! 3. Cross-platform Desktop -> Browser WASM -> Mobile tier negotiation, adaptive P95
//!    hysteresis downgrade/recovery, GPU-arena zero-leak assertions, all 30 WCAG AAA
//!    colorblind mana pips, and AccessKit narration for bot combat events.

use std::collections::BTreeSet;

use ef_commander_live_session::{DeckId, SessionPhase};
use ef_commander_smart_bots::{
    BarkSituation, BotPersonality, BotSeatSpec, FourBotMatchReport, run_four_personality_match,
    showcase_commander_smart_bots,
};
use ef_crossplatform_perf_hud::{
    BROWSER_WASM_HEAP_BUDGET_MB, BudgetBreachAlert, ColorblindPalette, CrossPlatformPerfHud,
    DEFAULT_DOWNGRADE_HYSTERESIS_TICKS, DEFAULT_UPGRADE_COOLDOWN_TICKS,
    DEFAULT_UPGRADE_HYSTERESIS_TICKS, FRAME_WINDOW_LEN, FrameSample, LivePoliteness,
    MOBILE_MIN_TOUCH_TARGET_DP, ManaColor, NarrationTrigger, PlatformCapabilities, PlatformTarget,
    RenderQualityTier, ScreenReaderRole, ThermalState, TransitionReason, UpscalerMode,
    WCAG_AAA_MIN_CONTRAST_X100, build_mana_palette, compute_wcag_contrast_ratio_x100,
    negotiate_tier,
};
use ef_interactive_tutorial_flow::chapters::SAMPLE_STARTER_DECKLIST;
use ef_interactive_tutorial_flow::engine::UNDO_BUTTON_WIDGET_ID;
use ef_interactive_tutorial_flow::{
    HintTier, InteractiveTutorialEngine, PlayerStepCommand, PulseHint, StepOutcome,
    TutorialChapterId, TutorialError, TutorialProgressSave, showcase_interactive_tutorial,
};
use ef_mtg_rules::PlayerId;

fn make_pod(personalities: [BotPersonality; 4], decks: [DeckId; 4]) -> [BotSeatSpec; 4] {
    [
        BotSeatSpec {
            seat: PlayerId(1),
            personality: personalities[0],
            deck: decks[0],
        },
        BotSeatSpec {
            seat: PlayerId(2),
            personality: personalities[1],
            deck: decks[1],
        },
        BotSeatSpec {
            seat: PlayerId(3),
            personality: personalities[2],
            deck: decks[2],
        },
        BotSeatSpec {
            seat: PlayerId(4),
            personality: personalities[3],
            deck: decks[3],
        },
    ]
}

fn all_known_barks_for(personality: BotPersonality) -> BTreeSet<&'static str> {
    let situations = [
        BarkSituation::MulliganKeep,
        BarkSituation::MulliganShip,
        BarkSituation::CastCommander,
        BarkSituation::CastSpell,
        BarkSituation::HoldMana,
        BarkSituation::Attack,
        BarkSituation::Lethal,
        BarkSituation::Block,
        BarkSituation::Pass,
    ];
    let mut out = BTreeSet::new();
    for situation in situations {
        for &line in personality.barks_for(situation) {
            let _ = out.insert(line);
        }
    }
    out
}

#[test]
fn qa_multi_seed_commander_bot_soak_all_five_personalities() {
    let scenarios: [(u64, [BotPersonality; 4], [DeckId; 4]); 8] = [
        (
            0x6240_0001_2026_0001,
            [
                BotPersonality::HertaComboControl,
                BotPersonality::BronyaTempoMidrange,
                BotPersonality::JingYuanTokenAggro,
                BotPersonality::AventurineHighRollPolitics,
            ],
            [
                DeckId::PenaconyReverie,
                DeckId::AstralExpress,
                DeckId::XianzhouLuofu,
                DeckId::BelobogCitadel,
            ],
        ),
        (
            0x6240_0002_2026_0002,
            [
                BotPersonality::BronyaTempoMidrange,
                BotPersonality::JingYuanTokenAggro,
                BotPersonality::AventurineHighRollPolitics,
                BotPersonality::StelleTrashPandaOpportunist,
            ],
            [
                DeckId::AstralExpress,
                DeckId::XianzhouLuofu,
                DeckId::BelobogCitadel,
                DeckId::PenaconyReverie,
            ],
        ),
        (
            0x6240_0003_2026_0003,
            [
                BotPersonality::JingYuanTokenAggro,
                BotPersonality::AventurineHighRollPolitics,
                BotPersonality::StelleTrashPandaOpportunist,
                BotPersonality::HertaComboControl,
            ],
            [
                DeckId::XianzhouLuofu,
                DeckId::BelobogCitadel,
                DeckId::AstralExpress,
                DeckId::PenaconyReverie,
            ],
        ),
        (
            0x6240_0004_2026_0004,
            [
                BotPersonality::AventurineHighRollPolitics,
                BotPersonality::StelleTrashPandaOpportunist,
                BotPersonality::HertaComboControl,
                BotPersonality::BronyaTempoMidrange,
            ],
            [
                DeckId::BelobogCitadel,
                DeckId::PenaconyReverie,
                DeckId::XianzhouLuofu,
                DeckId::AstralExpress,
            ],
        ),
        (
            0x6240_0005_2026_0005,
            [
                BotPersonality::StelleTrashPandaOpportunist,
                BotPersonality::HertaComboControl,
                BotPersonality::BronyaTempoMidrange,
                BotPersonality::JingYuanTokenAggro,
            ],
            [
                DeckId::AstralExpress,
                DeckId::PenaconyReverie,
                DeckId::BelobogCitadel,
                DeckId::XianzhouLuofu,
            ],
        ),
        (
            0x6240_0006_2026_0006,
            [
                BotPersonality::HertaComboControl,
                BotPersonality::StelleTrashPandaOpportunist,
                BotPersonality::AventurineHighRollPolitics,
                BotPersonality::JingYuanTokenAggro,
            ],
            [
                DeckId::PenaconyReverie,
                DeckId::BelobogCitadel,
                DeckId::AstralExpress,
                DeckId::XianzhouLuofu,
            ],
        ),
        (
            0x6240_0007_2026_0007,
            [
                BotPersonality::JingYuanTokenAggro,
                BotPersonality::BronyaTempoMidrange,
                BotPersonality::HertaComboControl,
                BotPersonality::StelleTrashPandaOpportunist,
            ],
            [
                DeckId::XianzhouLuofu,
                DeckId::AstralExpress,
                DeckId::PenaconyReverie,
                DeckId::BelobogCitadel,
            ],
        ),
        (
            0x6240_0008_2026_0008,
            [
                BotPersonality::AventurineHighRollPolitics,
                BotPersonality::JingYuanTokenAggro,
                BotPersonality::BronyaTempoMidrange,
                BotPersonality::HertaComboControl,
            ],
            [
                DeckId::BelobogCitadel,
                DeckId::XianzhouLuofu,
                DeckId::AstralExpress,
                DeckId::PenaconyReverie,
            ],
        ),
    ];

    let mut seen_personalities = BTreeSet::new();
    let mut barks_seen_by_personality = BTreeSet::new();

    // Run all 8 independent deterministic matches (plus replays) concurrently so the
    // full debug-mode soak finishes quickly on multi-core hosts.
    let results: Vec<(FourBotMatchReport, FourBotMatchReport)> = std::thread::scope(|scope| {
        let handles: Vec<_> = scenarios
            .iter()
            .map(|(seed, personalities, decks)| {
                let seed = *seed;
                let pod = make_pod(*personalities, *decks);
                scope.spawn(move || {
                    let report = run_four_personality_match(seed, pod);
                    let replay = run_four_personality_match(seed, pod);
                    (report, replay)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("bot soak worker thread panicked"))
            .collect()
    });

    let mut first_reports: Vec<FourBotMatchReport> = Vec::with_capacity(scenarios.len());

    for (idx, ((seed, _, _), (report, replay))) in scenarios.iter().zip(results).enumerate() {
        assert_eq!(report.seed, *seed, "scenario {idx}: seed mismatch");
        assert!(
            matches!(report.session_phase, SessionPhase::GameOver { .. }),
            "scenario {idx} (seed {seed:#x}): expected GameOver, got {:?} at turn {} after {} commands",
            report.session_phase,
            report.turn_number,
            report.total_commands
        );
        assert!(
            report.winner.is_some(),
            "scenario {idx}: completed match must report a winner"
        );
        assert!(
            report.winner_personality.is_some(),
            "scenario {idx}: completed match must report winner personality"
        );
        assert_eq!(
            report.rejected_commands, 0,
            "scenario {idx} (seed {seed:#x}): bot emitted rejected commands"
        );
        assert!(
            report.redaction_verified,
            "scenario {idx} (seed {seed:#x}): snapshot redaction invariant violated"
        );
        assert!(
            report.total_commands > 0 && report.turn_number >= 1,
            "scenario {idx}: match must progress meaningfully"
        );
        assert!(
            !report.sample_barks.is_empty(),
            "scenario {idx}: match must record non-empty in-character barks"
        );

        for bark in &report.sample_barks {
            assert!(
                !bark.bark.trim().is_empty(),
                "scenario {idx}: empty bark emitted by {:?}",
                bark.personality
            );
            let pool = all_known_barks_for(bark.personality);
            assert!(
                pool.contains(bark.bark.as_str()),
                "scenario {idx}: bark `{}` not in {:?} pool",
                bark.bark,
                bark.personality
            );
            let _ = barks_seen_by_personality.insert(bark.personality);
        }

        for seat in &report.seats {
            let _ = seen_personalities.insert(seat.personality);
            assert!(
                seat.commands_executed > 0,
                "scenario {idx}: seat {} took zero actions",
                seat.player
            );
        }

        // Verify exact deterministic replay digest on every single seed.
        assert_eq!(
            replay.replay_digest, report.replay_digest,
            "scenario {idx} (seed {seed:#x}): non-deterministic replay digest"
        );
        assert_eq!(
            replay.winner, report.winner,
            "scenario {idx}: replay winner mismatch"
        );
        assert_eq!(
            replay.total_commands, report.total_commands,
            "scenario {idx}: replay command count mismatch"
        );
        assert_eq!(
            replay.turn_number, report.turn_number,
            "scenario {idx}: replay turn count mismatch"
        );

        first_reports.push(report);
    }

    assert_eq!(
        seen_personalities.len(),
        BotPersonality::ALL.len(),
        "all 5 HSR personalities must participate across the 8-seed soak"
    );
    assert_eq!(
        barks_seen_by_personality.len(),
        BotPersonality::ALL.len(),
        "all 5 HSR personalities must emit in-character barks during soak"
    );

    // Every personality must populate every bark situation cleanly.
    for personality in BotPersonality::ALL {
        let pool = all_known_barks_for(personality);
        assert!(
            pool.len() >= 9,
            "{personality:?} should expose distinct barks across all 9 situations"
        );
    }

    let showcase = showcase_commander_smart_bots();
    assert_eq!(showcase.personalities.len(), 5);
    assert_eq!(showcase.match_report.rejected_commands, 0);
    assert!(showcase.match_report.redaction_verified);
    assert!(matches!(
        showcase.match_report.session_phase,
        SessionPhase::GameOver { .. }
    ));

    // Confirm distinct seeds produce distinct replay digests overall.
    let unique_digests: BTreeSet<u64> = first_reports.iter().map(|r| r.replay_digest).collect();
    assert!(
        unique_digests.len() >= 2,
        "expected distinct replay digests across 8 different seeds"
    );
}

#[test]
fn qa_full_five_chapter_tutorial_with_mistakes_undo_hints_and_save_roundtrip() {
    const MOXFIELD_SAMPLE: &str = "\
1 Astral Captain (HSR) 1 *CMDR*
1 Swords to Plowshares (ICE) 54
1 Primeval Titan (M11) 192
1 Silver-Bordered Express Ticket (UNF) 1
1 Lightning Bolt (STA) 42
1 Counterspell (MH2) 267
1 Sol Ring (CMM) 410
1 Steam Vents (RVR) 288
1 Command Tower (CMM) 420
";

    let mut engine = InteractiveTutorialEngine::new();

    // Locked-chapter guard before progression.
    assert!(matches!(
        engine.start_chapter(TutorialChapterId::CombatBlockingKeywords),
        Err(TutorialError::ChapterLocked(
            TutorialChapterId::CombatBlockingKeywords
        ))
    ));

    // Scripted mistake + happy-path sequence for every single chapter.
    let chapters_plan: [(TutorialChapterId, PlayerStepCommand, Vec<PlayerStepCommand>); 5] = [
        (
            TutorialChapterId::LandsManaCasting,
            PlayerStepCommand::CastSpell {
                card_id: "trail_scout".to_owned(),
                target: None,
            },
            vec![
                PlayerStepCommand::PlayLand {
                    card_id: "island_1".to_owned(),
                },
                PlayerStepCommand::TapManaSource {
                    card_id: "island_1".to_owned(),
                },
                PlayerStepCommand::TapManaSource {
                    card_id: "plains_1".to_owned(),
                },
                PlayerStepCommand::CastSpell {
                    card_id: "trail_scout".to_owned(),
                    target: None,
                },
                PlayerStepCommand::PassTurn,
                PlayerStepCommand::AcknowledgeStep,
            ],
        ),
        (
            TutorialChapterId::CombatBlockingKeywords,
            PlayerStepCommand::DeclareAttackers {
                attacker_ids: vec!["express_guard".to_owned()],
            },
            vec![
                PlayerStepCommand::InspectCombatPreview {
                    attacker_id: "express_guard".to_owned(),
                    blocker_id: Some("mire_viper".to_owned()),
                },
                PlayerStepCommand::DeclareAttackers {
                    attacker_ids: vec!["star_kite".to_owned(), "trail_behemoth".to_owned()],
                },
                PlayerStepCommand::AssignBlocker {
                    blocker_id: "canopy_archer".to_owned(),
                    attacker_id: "dusk_glider".to_owned(),
                },
                PlayerStepCommand::InspectCombatPreview {
                    attacker_id: "canopy_archer".to_owned(),
                    blocker_id: Some("dusk_glider".to_owned()),
                },
                PlayerStepCommand::ResolveCombatDamage,
                PlayerStepCommand::PassTurn,
            ],
        ),
        (
            TutorialChapterId::InstantSpeedStack,
            PlayerStepCommand::CastInstantResponse {
                card_id: "negate_spark".to_owned(),
                target_stack_id: "missing_stack_item".to_owned(),
            },
            vec![
                PlayerStepCommand::PassTurn,
                PlayerStepCommand::CastInstantResponse {
                    card_id: "negate_spark".to_owned(),
                    target_stack_id: "opp_blast_1".to_owned(),
                },
                PlayerStepCommand::ResolveTopOfStack,
                PlayerStepCommand::CastInstantResponse {
                    card_id: "phase_shift".to_owned(),
                    target_stack_id: "opp_shatter_2".to_owned(),
                },
                PlayerStepCommand::ResolveTopOfStack,
            ],
        ),
        (
            TutorialChapterId::CommanderCommandZone,
            // Note: c4_briefing is step 0; trigger mistake on step 1 after acknowledging briefing.
            PlayerStepCommand::PassTurn,
            vec![
                PlayerStepCommand::AcknowledgeStep,
                PlayerStepCommand::CastSpell {
                    card_id: "cmd_astral_captain".to_owned(),
                    target: None,
                },
                PlayerStepCommand::ChooseCommandZoneReplacement {
                    return_to_command_zone: true,
                },
                PlayerStepCommand::CastSpell {
                    card_id: "cmd_astral_captain".to_owned(),
                    target: None,
                },
                PlayerStepCommand::DeclareAttackers {
                    attacker_ids: vec!["cmd_astral_captain".to_owned()],
                },
                PlayerStepCommand::ResolveCombatDamage,
            ],
        ),
        (
            TutorialChapterId::DeckbuildingImportsRule0,
            PlayerStepCommand::VerifyDeckReady,
            vec![
                PlayerStepCommand::ImportDecklist {
                    raw_text: MOXFIELD_SAMPLE.to_owned(),
                },
                PlayerStepCommand::ReplaceDeckCard {
                    old_card: "Swords to Plowshares".to_owned(),
                    new_card: "Lightning Bolt".to_owned(),
                },
                PlayerStepCommand::RemoveDeckCard {
                    card_name: "Primeval Titan".to_owned(),
                },
                PlayerStepCommand::EnableRule0Override {
                    note: "Table agreed to allow Silver-Bordered Express Ticket.".to_owned(),
                },
                PlayerStepCommand::VerifyDeckReady,
            ],
        ),
    ];

    for (idx, (chapter, mistake_cmd, happy_cmds)) in chapters_plan.into_iter().enumerate() {
        let opening = engine
            .start_chapter(chapter)
            .expect("unlocked chapter must start cleanly");
        assert!(
            !opening.body.is_empty(),
            "{chapter:?}: empty opening prompt"
        );

        let pre_mistake_spotlight = engine
            .current_spotlight()
            .expect("active step must expose a SpotlightHighlight");
        assert!(
            !pre_mistake_spotlight.target_widget_id.is_empty(),
            "{chapter:?}: empty spotlight widget id"
        );

        // On Chapter 4, advance past the briefing step so a real mistake can fire on step 1.
        let mut cmds = happy_cmds;
        if chapter == TutorialChapterId::CommanderCommandZone {
            let first_cmd = cmds.remove(0);
            let out = engine
                .submit_command(first_cmd)
                .expect("briefing acknowledge must succeed");
            assert!(matches!(out, StepOutcome::Advanced { .. }));
        }

        let mistake_step_index = engine.current_step_index();
        let expected_step_spotlight = engine
            .current_spotlight()
            .expect("active step must expose spotlight before mistake");

        // 1. Trigger mistake pause and verify recovery spotlight redirects to Undo button.
        let mistake_out = engine
            .submit_command(mistake_cmd)
            .expect("mistake command must pause cleanly without error");
        match mistake_out {
            StepOutcome::MistakePaused {
                explanation,
                current_hint_tier,
                undo_available,
                undo_widget_id,
                ..
            } => {
                assert!(!explanation.is_empty(), "{chapter:?}: empty mistake text");
                assert_eq!(current_hint_tier, HintTier::Nudge);
                assert!(undo_available);
                assert_eq!(undo_widget_id, UNDO_BUTTON_WIDGET_ID);
            }
            other => panic!("{chapter:?}: expected MistakePaused, got {other:?}"),
        }
        let recovery_spotlight = engine
            .current_spotlight()
            .expect("mistake pause must spotlight Undo button");
        assert_eq!(recovery_spotlight.target_widget_id, UNDO_BUTTON_WIDGET_ID);
        assert_eq!(recovery_spotlight.pulse_hint, PulseHint::Recovery);

        // 2. Verify 3-tier hint escalation (Nudge was issued on mistake -> Specific -> ShowExactClick -> clamped).
        let h2 = engine
            .request_hint()
            .expect("second hint should escalate to Specific");
        assert_eq!(h2.tier, HintTier::Specific);
        assert_eq!(h2.spotlight.pulse_hint, PulseHint::Attention);
        assert!(!h2.text.is_empty());

        let h3 = engine
            .request_hint()
            .expect("third hint should escalate to ShowExactClick");
        assert_eq!(h3.tier, HintTier::ShowExactClick);
        assert_eq!(h3.spotlight.pulse_hint, PulseHint::ExactClick);
        assert_eq!(
            h3.spotlight.target_widget_id,
            expected_step_spotlight.target_widget_id
        );
        assert!(!h3.text.is_empty());
        assert_ne!(h2.text, h3.text);

        let h4 = engine
            .request_hint()
            .expect("hint past top tier should clamp safely");
        assert_eq!(h4.tier, HintTier::ShowExactClick);

        // 3. UndoLastStep recovery clears mistake pause and restores exact step index & spotlight.
        let undo_out = engine
            .submit_command(PlayerStepCommand::UndoLastStep)
            .expect("undo must succeed after mistake pause");
        assert!(matches!(
            undo_out,
            StepOutcome::Undone { restored_step_index, .. } if restored_step_index == mistake_step_index
        ));
        assert!(engine.active_mistake().is_none());
        let restored_spotlight = engine
            .current_spotlight()
            .expect("restored step must expose its spotlight");
        assert_eq!(
            restored_spotlight.target_widget_id,
            expected_step_spotlight.target_widget_id
        );

        // On Chapter 5, also verify invalid empty Rule-0 note pauses cleanly before happy path.
        let mut completed = false;
        let mut unlocked_next = None;
        for cmd in cmds {
            if chapter == TutorialChapterId::DeckbuildingImportsRule0
                && matches!(cmd, PlayerStepCommand::EnableRule0Override { .. })
            {
                let bad_rule0 = engine
                    .submit_command(PlayerStepCommand::EnableRule0Override {
                        note: "   ".to_owned(),
                    })
                    .expect("empty rule0 note should pause as mistake");
                assert!(matches!(bad_rule0, StepOutcome::MistakePaused { .. }));
                let _ = engine
                    .submit_command(PlayerStepCommand::UndoLastStep)
                    .expect("undo after empty rule0 note must succeed");
            }

            let out = engine
                .submit_command(cmd)
                .expect("happy-path command must succeed");
            match out {
                StepOutcome::Advanced {
                    chapter_completed,
                    next_chapter_unlocked,
                    ..
                } => {
                    completed = chapter_completed;
                    if next_chapter_unlocked.is_some() {
                        unlocked_next = next_chapter_unlocked;
                    }
                }
                other => panic!("{chapter:?}: expected Advanced, got {other:?}"),
            }
        }

        assert!(completed, "{chapter:?}: chapter must complete cleanly");
        if let Some(next) = chapter.next() {
            assert_eq!(
                unlocked_next,
                Some(next),
                "completing chapter {} must unlock {next:?}",
                idx + 1
            );
        } else {
            assert_eq!(unlocked_next, None);
        }

        if chapter == TutorialChapterId::DeckbuildingImportsRule0 {
            let board = engine.current_board();
            assert!(
                board.imported_deck_format.is_some(),
                "Chapter 5 must record imported deck format"
            );
            assert!(
                board.imported_card_count > 0,
                "Chapter 5 must parse live Moxfield deck cards"
            );
            assert!(board.rule0_override_enabled);
            assert!(board.rule0_note.is_some());
            assert!(
                board.deck_issues.iter().all(|i| i.resolved),
                "all Chapter 5 deck issues must be resolved or Rule-0 approved"
            );
        }
    }

    assert!(engine.progress_save().all_completed());
    assert_eq!(engine.progress_save().completion_percent(), 100);
    assert_eq!(engine.progress_save().mistakes_total, 6);
    assert_eq!(engine.progress_save().undos_total, 6);
    assert!(engine.progress_save().hints_used_total >= 15);

    // JSON round-trip preserves exact save state and deterministic digest.
    let save_json = engine
        .save_json()
        .expect("TutorialProgressSave must serialize to JSON");
    let decoded_save = TutorialProgressSave::from_json(&save_json)
        .expect("TutorialProgressSave must deserialize cleanly");
    assert_eq!(&decoded_save, engine.progress_save());

    let reloaded = InteractiveTutorialEngine::load_save_json(&save_json)
        .expect("engine reload from JSON must succeed");
    assert!(reloaded.progress_save().all_completed());
    assert_eq!(reloaded.progress_save().completion_percent(), 100);
    assert_eq!(reloaded.progress_save().mistakes_total, 6);
    assert_eq!(reloaded.progress_save().undos_total, 6);

    // Also verify skip/resume toggle preserves completion state.
    let mut skip_check = reloaded;
    skip_check.skip_tutorial();
    assert!(skip_check.is_skipped());
    skip_check.resume_tutorial();
    assert!(!skip_check.is_skipped());

    // Sanity-check built-in starter decklist showcase.
    let showcase = showcase_interactive_tutorial();
    assert_eq!(showcase.chapters_completed, 5);
    assert_eq!(showcase.completion_percent, 100);
    assert!(showcase.mistake_undo_verified);
    assert!(showcase.save_round_trip_verified);
    assert_eq!(
        showcase.hint_tiers_observed,
        vec![
            HintTier::Nudge,
            HintTier::Specific,
            HintTier::ShowExactClick
        ]
    );
    assert!(!SAMPLE_STARTER_DECKLIST.is_empty());
}

#[test]
fn qa_crossplatform_tier_hysteresis_arena_wcag_aaa_and_accesskit() {
    // 1. Priority-tiered negotiation: Desktop RTX 4090 Ultra -> Browser WebGPU -> Mobile Thermal Saver.
    let desktop = negotiate_tier(&PlatformCapabilities::desktop_rtx_4090());
    assert_eq!(desktop.platform_target, PlatformTarget::Desktop);
    assert_eq!(desktop.tier, RenderQualityTier::DesktopUltraRaytraced);
    assert_eq!(desktop.priority_rank, 1);
    assert!(desktop.hardware_raytracing);
    assert!(desktop.solari_lighting);
    assert_eq!(desktop.upscaler, UpscalerMode::DlssRr);
    assert_eq!(desktop.physics_tick_hz, 120);
    assert_eq!(desktop.target_fps, 120);
    assert_eq!(desktop.frame_budget_us, 8_333);

    let browser = negotiate_tier(&PlatformCapabilities::browser_webgpu_isolated());
    assert_eq!(browser.platform_target, PlatformTarget::BrowserWasm);
    assert_eq!(browser.tier, RenderQualityTier::BrowserWebGpu);
    assert_eq!(browser.priority_rank, 2);
    assert_eq!(
        browser.wasm_heap_budget_mb,
        Some(BROWSER_WASM_HEAP_BUDGET_MB)
    );
    assert!(browser.shared_array_buffer_enabled);
    assert!(
        browser.arena_budget_bytes <= u64::from(BROWSER_WASM_HEAP_BUDGET_MB) * 1024 * 1024,
        "browser arena budget must fit inside 256 MB WASM heap cap"
    );

    let webgl2 = negotiate_tier(&PlatformCapabilities::BrowserWasm {
        webgpu_available: false,
        webgl2_available: true,
        coop_coep_isolated: false,
        wasm_heap_limit_mb: 512,
    });
    assert_eq!(webgl2.tier, RenderQualityTier::BrowserWebGl2Fallback);
    assert_eq!(
        webgl2.wasm_heap_budget_mb,
        Some(BROWSER_WASM_HEAP_BUDGET_MB)
    );
    assert!(!webgl2.shared_array_buffer_enabled);

    let mut mobile_hud =
        CrossPlatformPerfHud::with_defaults(PlatformCapabilities::mobile_vulkan_nominal());
    assert_eq!(
        mobile_hud.active_tier(),
        RenderQualityTier::MobileVulkanMetal
    );
    assert_eq!(mobile_hud.active_profile().priority_rank, 3);
    assert!(mobile_hud.active_profile().min_touch_target_dp >= MOBILE_MIN_TOUCH_TARGET_DP);
    assert!(mobile_hud.accessibility().touch_target_dp >= MOBILE_MIN_TOUCH_TARGET_DP);

    let thermal_evt = mobile_hud.record_thermal_state(ThermalState::Serious);
    assert!(thermal_evt.changed);
    assert_eq!(thermal_evt.to, RenderQualityTier::MobileThermalSaver);
    assert_eq!(thermal_evt.reason, TransitionReason::ThermalThrottle);
    assert_eq!(mobile_hud.active_profile().target_fps, 30);
    assert!(
        mobile_hud
            .snapshot()
            .alerts
            .iter()
            .any(|a| matches!(a, BudgetBreachAlert::ThermalThrottleActive { .. }))
    );

    // 2. Adaptive P95 hysteresis downgrade & recovery on Desktop RTX 4090.
    let mut hud = CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    let mut downgraded = false;
    for tick in 0..DEFAULT_DOWNGRADE_HYSTERESIS_TICKS {
        let evt = hud.record_frame(FrameSample {
            frame_us: 14_500, // exceeds 8_333 us Ultra budget
            draw_calls: 1_800,
            hologram_summons: 20,
            network_rtt_ms: 22,
        });
        if tick + 1 < DEFAULT_DOWNGRADE_HYSTERESIS_TICKS {
            assert!(
                !evt.changed,
                "must hold before downgrade hysteresis threshold"
            );
        } else {
            assert!(evt.changed, "must downgrade on hysteresis tick threshold");
            assert_eq!(evt.from, RenderQualityTier::DesktopUltraRaytraced);
            assert_eq!(evt.to, RenderQualityTier::DesktopHighSolari);
            assert_eq!(evt.reason, TransitionReason::FrameBudgetExceeded);
            downgraded = true;
        }
    }
    assert!(downgraded);

    // Feed healthy frames through cooldown + rolling window + upgrade streak to confirm recovery back to Ultra.
    let mut recovered = false;
    for _ in 0..(FRAME_WINDOW_LEN as u32
        + DEFAULT_UPGRADE_COOLDOWN_TICKS
        + DEFAULT_UPGRADE_HYSTERESIS_TICKS)
    {
        let evt = hud.record_frame(FrameSample {
            frame_us: 4_500,
            draw_calls: 900,
            hologram_summons: 8,
            network_rtt_ms: 18,
        });
        if evt.changed && evt.to == RenderQualityTier::DesktopUltraRaytraced {
            assert_eq!(evt.reason, TransitionReason::HeadroomRecovered);
            recovered = true;
            break;
        }
    }
    assert!(
        recovered,
        "expected adaptive hysteresis to recover back to DesktopUltraRaytraced"
    );

    // 3. Browser WASM heap breach alert check.
    let mut wasm_hud =
        CrossPlatformPerfHud::with_defaults(PlatformCapabilities::browser_webgpu_isolated());
    wasm_hud.record_wasm_heap_mb(BROWSER_WASM_HEAP_BUDGET_MB + 12);
    assert!(
        wasm_hud
            .snapshot()
            .alerts
            .iter()
            .any(|a| matches!(a, BudgetBreachAlert::WasmHeapBudgetBreach { .. }))
    );

    // 4. GPU-arena zero_leak_assert(): clean -> leaked error + alert -> freed clean.
    assert!(hud.zero_leak_assert().is_ok());
    let alloc_bytes = 64 * 1024 * 1024;
    hud.arena_mut().record_alloc(alloc_bytes);
    let leak_err = hud
        .zero_leak_assert()
        .expect_err("live GPU allocation must trigger zero_leak_assert failure");
    assert_eq!(
        leak_err,
        ef_crossplatform_perf_hud::PerfHudError::GpuArenaLeak {
            leaked_bytes: alloc_bytes
        }
    );
    assert!(
        hud.snapshot()
            .alerts
            .iter()
            .any(|a| matches!(a, BudgetBreachAlert::GpuArenaLeakDetected { leaked_bytes } if *leaked_bytes == alloc_bytes))
    );
    assert!(hud.arena_mut().record_free(alloc_bytes));
    assert!(hud.zero_leak_assert().is_ok());
    assert!(
        !hud.snapshot()
            .alerts
            .iter()
            .any(|a| matches!(a, BudgetBreachAlert::GpuArenaLeakDetected { .. }))
    );

    // 5. All 30 WCAG AAA >= 7:1 colorblind mana pips (5 palettes x 6 mana colors).
    let mut total_pips = 0usize;
    for palette in ColorblindPalette::ALL {
        let glyphs = build_mana_palette(palette);
        assert_eq!(glyphs.len(), ManaColor::ALL.len());
        let mut letters = BTreeSet::new();
        let mut shapes = BTreeSet::new();
        let mut symbols = BTreeSet::new();
        for glyph in glyphs {
            total_pips += 1;
            let recomputed =
                compute_wcag_contrast_ratio_x100(&glyph.foreground_hex, &glyph.background_hex)
                    .expect("valid hex colors");
            assert_eq!(glyph.contrast_ratio_x100, recomputed);
            assert!(
                glyph.contrast_ratio_x100 >= WCAG_AAA_MIN_CONTRAST_X100,
                "palette {palette:?} color {:?} contrast {} < {}",
                glyph.color,
                glyph.contrast_ratio_x100,
                WCAG_AAA_MIN_CONTRAST_X100
            );
            assert!(letters.insert(glyph.letter_badge));
            assert!(shapes.insert(glyph.shape_name));
            assert!(symbols.insert(glyph.ascii_symbol));
        }
    }
    assert_eq!(total_pips, 30);

    // 6. AccessKit screen-reader narration for real bot combat & reduced-motion events.
    let bot_report = run_four_personality_match(
        0x6240_A11E_2026_0001,
        ef_commander_smart_bots::default_four_personality_pod(),
    );
    let combat_bark = bot_report
        .sample_barks
        .first()
        .expect("bot match must produce sample barks for narration");
    let combat_ann = hud.narrate(&NarrationTrigger::CombatDamage {
        source: combat_bark.personality.display_name().to_owned(),
        target: "Player 2".to_owned(),
        amount: 5,
        is_commander_damage: true,
    });
    assert_eq!(combat_ann.role, ScreenReaderRole::Alert);
    assert_eq!(combat_ann.politeness, LivePoliteness::Assertive);
    assert!(combat_ann.description.contains("commander combat damage"));
    assert!(combat_ann.description.contains("5"));

    let lethal_life = hud.narrate(&NarrationTrigger::LifeUpdate {
        player: "Player 2".to_owned(),
        old_life: 3,
        new_life: 0,
    });
    assert_eq!(lethal_life.role, ScreenReaderRole::Alert);
    assert_eq!(lethal_life.politeness, LivePoliteness::Assertive);

    let lethal_cmd = hud.narrate(&NarrationTrigger::CommanderDamageUpdate {
        victim: "Player 3".to_owned(),
        commander_owner: combat_bark.personality.display_name().to_owned(),
        commander_name: "General".to_owned(),
        total_damage: 21,
    });
    assert_eq!(lethal_cmd.role, ScreenReaderRole::Alert);
    assert!(lethal_cmd.description.contains("Lethal commander damage"));

    hud.accessibility_mut().reduced_motion = true;
    assert_eq!(hud.summon_duration_ms(1_500), 0);
    let cast_ann = hud.narrate(&NarrationTrigger::CardCast {
        caster: combat_bark.personality.display_name().to_owned(),
        card_name: "Lightning Bolt".to_owned(),
        mana_cost: "R".to_owned(),
        targets: vec!["Player 4".to_owned()],
    });
    assert!(cast_ann.description.contains("R (triangle)"));
    assert!(cast_ann.description.contains("Summon animation skipped"));

    assert!(hud.focus_ring_mut().focus_next().is_some());
    assert!(hud.focus_ring().ring_visible);
    assert!(hud.snapshot_json().is_ok());
}
