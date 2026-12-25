//! Integration tests covering story catalog integrity, cue firing, deterministic
//! bot decisions, 4-player Commander pod simulation, and JSON round-tripping.

use std::collections::BTreeSet;

use ef_mtg_rules::{
    CardDefId, CommanderLegality, FormatRules, GameState, ManaUnit, ObjectId, PlayerId, StackItem,
    StackItemKind, StepOrPhase,
};
use ef_stage3d_core::SoundCueType;
use ef_story_duel::{
    BotDecision, BotPersona, EncounterMode, GuidanceTierHint, PodError, PodScriptEvent,
    PodSimulationReport, StoryEncounterSpec, choose_bot_decision, find_encounter,
    run_pod_turn_loop, run_pod_turn_loop_with_events, story_catalog,
};

#[test]
fn catalog_integrity_and_spoiler_firewall() {
    let catalog = story_catalog();
    assert_eq!(catalog.len(), 3);

    let mut ids = BTreeSet::new();
    for spec in &catalog {
        assert!(
            ids.insert(spec.encounter_id.clone()),
            "duplicate encounter_id: {}",
            spec.encounter_id
        );
        assert!(spec.seats.len() >= 2);
        assert!(
            spec.validate_spoiler_firewall().is_ok(),
            "spoiler firewall failed on {}",
            spec.encounter_id
        );

        let serialized = serde_json::to_string(spec).expect("serialize encounter");
        assert!(!serialized.is_empty());

        for seat in &spec.seats {
            let card_def = seat.to_commander_card_def(format!("cmd-{}", seat.seat_id.0));
            assert_eq!(card_def.commander_legality, CommanderLegality::Single);
            assert!(card_def.is_legendary);
            assert!(card_def.can_be_commander);
        }

        for hook in &spec.cue_hooks {
            let event = hook.to_sound_event();
            if hook.boss_phase.is_some() {
                assert_eq!(event.cue_type, SoundCueType::BossPhase);
            }
        }
    }

    let act0 = find_encounter("hss-act-00-doomsday-beast").expect("act 0 present");
    assert_eq!(act0.mode, EncounterMode::GuidedTutorial);
    assert!(act0.assist.safe_rewind_enabled);
    assert_eq!(
        act0.assist.recommended_guidance_tier,
        GuidanceTierHint::HandHeld
    );

    let act1 = find_encounter("jarilo-act-01-cocolia").expect("act 1 present");
    assert_eq!(act1.mode, EncounterMode::SinglePlayerStory);
    assert!(act1.assist.safe_rewind_enabled);
    assert_eq!(
        act1.assist.recommended_guidance_tier,
        GuidanceTierHint::ContextualHints
    );

    let pod = find_encounter("parlor-pod-01-astral-express").expect("pod present");
    assert_eq!(
        pod.mode,
        EncounterMode::MultiplayerCommanderPod { seat_count: 4 }
    );
    assert_eq!(pod.format, FormatRules::Commander);
    assert_eq!(pod.seats.len(), 4);
}

#[test]
fn act0_and_act1_cue_hooks_fire_deterministically() {
    let act0 = find_encounter("hss-act-00-doomsday-beast").expect("act 0 present");
    let report0_a = run_pod_turn_loop(&act0, 6).expect("act 0 loop succeeds");
    let report0_b = run_pod_turn_loop(&act0, 6).expect("act 0 repeat succeeds");
    assert_eq!(report0_a, report0_b);
    assert_eq!(report0_a.total_turns, 6);
    assert!(report0_a.reached_turn_limit);
    assert!(
        report0_a
            .fired_cue_hooks
            .contains(&"hss-00-start".to_owned())
    );
    assert!(
        report0_a
            .fired_cue_hooks
            .contains(&"hss-00-turn-2".to_owned())
    );
    assert!(
        report0_a
            .fired_cue_hooks
            .contains(&"hss-00-boss-phase-2".to_owned())
    );

    let act1 = find_encounter("jarilo-act-01-cocolia").expect("act 1 present");
    let scripted_events = [
        PodScriptEvent::CommanderFirstCast {
            turn: 2,
            commander: ObjectId(2),
        },
        PodScriptEvent::SetPlayerLife {
            turn: 3,
            player: PlayerId(1),
            life: 18,
        },
        PodScriptEvent::BossPhaseShift { turn: 3, phase: 2 },
    ];
    let report1 = run_pod_turn_loop_with_events(&act1, 6, &scripted_events)
        .expect("act 1 scripted loop succeeds");
    assert!(
        report1
            .fired_cue_hooks
            .contains(&"jarilo-01-start".to_owned())
    );
    assert!(
        report1
            .fired_cue_hooks
            .contains(&"jarilo-01-turn-3".to_owned())
    );
    assert!(
        report1
            .fired_cue_hooks
            .contains(&"jarilo-01-commander-cast".to_owned())
    );
    assert!(
        report1
            .fired_cue_hooks
            .contains(&"jarilo-01-boss-threshold".to_owned())
    );
    assert!(
        report1
            .fired_cue_hooks
            .contains(&"jarilo-01-boss-phase-2".to_owned())
    );
}

#[test]
fn act1_victory_cue_fires_when_opponent_eliminated() {
    let act1 = find_encounter("jarilo-act-01-cocolia").expect("act 1 present");
    let events = [PodScriptEvent::SetPlayerLife {
        turn: 2,
        player: PlayerId(1),
        life: 0,
    }];
    let report = run_pod_turn_loop_with_events(&act1, 10, &events).expect("victory simulation");
    assert!(!report.reached_turn_limit);
    assert_eq!(report.final_active_players, 1);
    assert!(
        report
            .fired_cue_hooks
            .contains(&"jarilo-01-victory".to_owned())
    );
    assert!(
        !report
            .fired_cue_hooks
            .contains(&"jarilo-01-defeat".to_owned())
    );
}

#[test]
fn four_player_commander_pod_runs_hundred_turns_deterministically() {
    let pod = find_encounter("parlor-pod-01-astral-express").expect("pod present");
    let seat_ids: Vec<PlayerId> = pod.seats.iter().map(|s| s.seat_id).collect();
    let initial = GameState::new_game(pod.format, seat_ids).expect("new commander state");
    for player in initial.players.values() {
        assert_eq!(player.life, 40);
    }

    let first = run_pod_turn_loop(&pod, 100).expect("100-turn pod run");
    let second = run_pod_turn_loop(&pod, 100).expect("repeat 100-turn pod run");

    assert_eq!(first, second);
    assert_eq!(first.total_turns, 100);
    assert!(first.reached_turn_limit);
    assert_eq!(first.final_active_players, 4);
    assert!(
        first.total_priority_passes > 400,
        "expected > 400 priority passes, got {}",
        first.total_priority_passes
    );
    assert!(
        first
            .fired_cue_hooks
            .contains(&"parlor-01-start".to_owned())
    );
    assert!(
        first
            .fired_cue_hooks
            .contains(&"parlor-01-turn-4".to_owned())
    );
    assert!(
        first
            .fired_cue_hooks
            .contains(&"parlor-01-turn-20".to_owned())
    );
}

#[test]
fn bot_decisions_are_deterministic_and_persona_distinct() {
    let mut state = GameState::new_game(FormatRules::Commander, vec![PlayerId(0), PlayerId(1)])
        .expect("init state");
    assert_eq!(
        choose_bot_decision(&state, PlayerId(0), BotPersona::Aggressive),
        BotDecision::AdvanceStep
    );

    state.phase = StepOrPhase::PrecombatMain;
    state
        .players
        .get_mut(&PlayerId(0))
        .expect("p0")
        .mana_pool
        .add(ManaUnit::Colorless, 2);
    assert!(matches!(
        choose_bot_decision(&state, PlayerId(0), BotPersona::Aggressive),
        BotDecision::HoldForResponse { .. }
    ));
    assert_eq!(
        choose_bot_decision(&state, PlayerId(0), BotPersona::TutorialSparringPartner),
        BotDecision::PassPriority
    );

    state.stack.push(StackItem {
        id: ObjectId(99),
        kind: StackItemKind::Spell {
            object_id: ObjectId(99),
            controller: PlayerId(1),
            card_def_id: CardDefId::new("test-spell"),
        },
    });
    assert!(matches!(
        choose_bot_decision(&state, PlayerId(0), BotPersona::Control),
        BotDecision::HoldForResponse { .. }
    ));
    assert!(matches!(
        choose_bot_decision(&state, PlayerId(0), BotPersona::PoliticalCommander),
        BotDecision::HoldForResponse { .. }
    ));

    state.players.get_mut(&PlayerId(0)).expect("p0").life = 0;
    assert_eq!(
        choose_bot_decision(&state, PlayerId(0), BotPersona::TutorialSparringPartner),
        BotDecision::Concede
    );
}

#[test]
fn serde_json_round_trip_and_preflight_errors() {
    let pod = find_encounter("parlor-pod-01-astral-express").expect("pod present");
    let spec_json = serde_json::to_string_pretty(&pod).expect("serialize spec");
    let decoded_spec: StoryEncounterSpec =
        serde_json::from_str(&spec_json).expect("deserialize spec");
    assert_eq!(decoded_spec, pod);

    let report = run_pod_turn_loop(&pod, 10).expect("pod run");
    let report_json = serde_json::to_string_pretty(&report).expect("serialize report");
    let decoded_report: PodSimulationReport =
        serde_json::from_str(&report_json).expect("deserialize report");
    assert_eq!(decoded_report, report);

    assert_eq!(run_pod_turn_loop(&pod, 0), Err(PodError::ZeroMaxTurns));

    let mut bad_pod = pod;
    bad_pod.mode = EncounterMode::MultiplayerCommanderPod { seat_count: 3 };
    assert_eq!(
        run_pod_turn_loop(&bad_pod, 5),
        Err(PodError::SeatCountMismatch {
            expected: 3,
            actual: 4,
        })
    );
}
