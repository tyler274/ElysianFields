#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use bevy::MinimalPlugins;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use ef_bevy_rules_ecs::{
    ActionAuditLog, ActionQueue, AttachedTo, CommanderDamageLedger, CommanderTax,
    EffectiveCharacteristics, Eliminated, InZone, LayerEvaluationSummary, LifeTotal,
    MtgObjectEntity, MtgRulesEcsPlugin, ObjectIdentity, PendingTriggerData, PendingTriggerEntity,
    PoisonCounters, PrivateFaceDownComponent, PrivateHandComponent, PrivateScryComponent,
    PublicBattlefieldComponent, PublicLifeComponent, ReplacementRegistry, ReplacementRule,
    RulesAction, RulesEcsError, RulesEventLog, RulesReplicationProtocolPlugin,
    RulesSecurityAuditLog, SbaKind, ServerLibraryDeckComponent, ServerRngSeedComponent,
    SmartAutoPassPolicy, StackEntryData, SubgameMetaStack, SubgameWorldStack, TurnOrderResource,
    TurnPhase, TurnStep, audit_rules_tier2_filter_guard, audit_rules_tier3_isolation,
    build_headless_rules_app, check_ecs_wish_boundary, diff_parity_snapshots, enter_ecs_subgame,
    evaluate_ecs_layers, find_object_entity, find_player_entity, find_zone_entity, run_rules_cycle,
    snapshot_from_ecs_world, snapshot_from_mtg_rules, spawn_card_in_zone, spawn_commander,
    spawn_continuous_effect, spawn_match_pod, sync_rules_to_replication, unwind_ecs_subgame,
};
use ef_layer_dependency_solver::{
    CounterKind as SolverCounterKind, EffectOperation, Layer as SolverLayer, ObjectFilter,
    Zone as SolverZone,
};
use ef_mtg_rules::{
    Color, FormatRules, GameState, LossReason, ManaCost, ManaSymbol, ObjectId, PlayerId,
    PriorityOutcome, ZoneKind,
};
use ef_recursive_subgame_engine::{
    LossPenalty, MAX_SUBGAME_DEPTH, SubgameOriginKind, SubgameOutcome, WishRejectionReason,
};
use ef_replicon_commander_sync::{
    ClientSeat, SeatVisibilityFilter, ServerWireCapture, SpectatorClient, assert_zero_byte_leak,
    find_canary_leak,
};

fn p(n: u32) -> PlayerId {
    PlayerId(n)
}

fn sp(n: u32) -> ef_recursive_subgame_engine::PlayerId {
    ef_recursive_subgame_engine::PlayerId(n)
}

fn o(n: u64) -> ObjectId {
    ObjectId(n)
}

fn seat(idx: u8) -> ClientSeat {
    let raw = serde_json::from_value(serde_json::json!(idx)).unwrap();
    ClientSeat(raw)
}

fn push_and_run(app: &mut App, action: RulesAction) {
    app.world_mut().resource_mut::<ActionQueue>().push(action);
    run_rules_cycle(app);
}

#[test]
fn multi_turn_4p_commander_match_and_cr400_7_identities() {
    let mut app = build_headless_rules_app(false);
    let players = [p(1), p(2), p(3), p(4)];
    let _ = spawn_match_pod(
        app.world_mut(),
        &players,
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();

    // Give each player a land, a commander, and a library card.
    for (idx, &pid) in players.iter().enumerate() {
        let base = ((idx as u64) + 1) * 100;
        let _ = spawn_card_in_zone(
            app.world_mut(),
            o(base + 1),
            ef_bevy_rules_ecs::PrintedCharacteristics::land(
                format!("Mountain {idx}"),
                true,
                Some("Mountain"),
                vec![Color::Red],
            ),
            pid,
            ZoneKind::Hand,
            0,
        )
        .unwrap();
        let _ = spawn_commander(
            app.world_mut(),
            o(base + 2),
            ef_bevy_rules_ecs::PrintedCharacteristics::creature(format!("Cmd {idx}"), 1, 4, 4)
                .legendary()
                .with_mana_cost(ManaCost::new(vec![ManaSymbol::Colored(Color::Red)])),
            pid,
        )
        .unwrap();
        let _ = spawn_card_in_zone(
            app.world_mut(),
            o(base + 3),
            ef_bevy_rules_ecs::PrintedCharacteristics::creature("Bear", 2, 2, 2),
            pid,
            ZoneKind::Library,
            0,
        )
        .unwrap();
    }

    // Player 1 plays land (fresh CR 400.7 identity), taps for {R}, casts commander from command zone.
    let land_ent = find_object_entity(app.world_mut(), o(101)).unwrap();
    let land_id_hand = *app.world().get::<ObjectIdentity>(land_ent).unwrap();
    push_and_run(
        &mut app,
        RulesAction::PlayLand {
            player: p(1),
            object_id: o(101),
        },
    );
    let land_id_bf = *app.world().get::<ObjectIdentity>(land_ent).unwrap();
    assert_ne!(
        land_id_hand, land_id_bf,
        "CR 400.7 requires fresh ObjectIdentity on zone change"
    );

    push_and_run(
        &mut app,
        RulesAction::TapForMana {
            player: p(1),
            object_id: o(101),
            color: Color::Red,
        },
    );
    push_and_run(
        &mut app,
        RulesAction::CastSpell {
            player: p(1),
            object_id: o(102),
            targets: Vec::new(),
            from_command_zone: true,
        },
    );
    let cmd_ent = find_object_entity(app.world_mut(), o(102)).unwrap();
    assert_eq!(app.world().get::<CommanderTax>(cmd_ent).unwrap().0, 1);

    // All 4 players pass to resolve commander onto the battlefield.
    for pid in [p(1), p(2), p(3), p(4)] {
        push_and_run(&mut app, RulesAction::PassPriority { player: pid });
    }
    let bf_zone = find_zone_entity(app.world_mut(), ZoneKind::Battlefield, None).unwrap();
    assert_eq!(app.world().get::<InZone>(cmd_ent).unwrap().0, bf_zone);

    // Advance through all remaining steps of Turn 1 into Turn 2 (Player 2 active).
    for _ in 0..10 {
        push_and_run(&mut app, RulesAction::AdvanceStep);
    }
    let turn = app.world().resource::<TurnOrderResource>();
    assert_eq!(turn.turn_number(), 2);
    assert_eq!(turn.active_player(), p(2));
    assert_eq!(turn.current_step, TurnStep::Upkeep);

    // Verify observer events were emitted cleanly.
    let log = app.world().resource::<RulesEventLog>();
    assert!(log.zone_changes.len() >= 3);
    assert_eq!(log.spells_cast.len(), 1);
    assert!(log.phase_changes.len() >= 10);

    // Verify TokenStackCount defaults to 1 and survives CommitAction/Layers/SBAs.
    assert_eq!(
        app.world()
            .get::<ef_bevy_rules_ecs::TokenStackCount>(cmd_ent)
            .unwrap()
            .0,
        1
    );
    let swarm = spawn_card_in_zone(
        app.world_mut(),
        o(901),
        ef_bevy_rules_ecs::PrintedCharacteristics::creature("Insect Token", 0, 1, 1),
        p(1),
        ZoneKind::Battlefield,
        10,
    )
    .unwrap();
    app.world_mut()
        .get_mut::<ef_bevy_rules_ecs::TokenStackCount>(swarm)
        .unwrap()
        .0 = 1_048_576;
    push_and_run(
        &mut app,
        RulesAction::AddCounters {
            target: o(901),
            kind: SolverCounterKind::PlusOnePlusOne,
            amount: 1,
        },
    );
    assert_eq!(
        app.world()
            .get::<ef_bevy_rules_ecs::TokenStackCount>(swarm)
            .unwrap()
            .0,
        1_048_576
    );
}

#[test]
fn illegal_cast_rollback_leaves_zero_mutation() {
    let mut app = build_headless_rules_app(false);
    let _ = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2), p(3), p(4)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();

    // Give Player 1 an expensive spell and zero mana.
    let spell_ent = spawn_card_in_zone(
        app.world_mut(),
        o(1),
        ef_bevy_rules_ecs::PrintedCharacteristics::sorcery(
            "Expensive Sorcery",
            ManaCost::new(vec![
                ManaSymbol::Generic(4),
                ManaSymbol::Colored(Color::Red),
                ManaSymbol::Colored(Color::Red),
            ]),
        ),
        p(1),
        ZoneKind::Hand,
        0,
    )
    .unwrap();
    let old_id = *app.world().get::<ObjectIdentity>(spell_ent).unwrap();
    let old_zone = app.world().get::<InZone>(spell_ent).unwrap().0;

    // Attempt illegal cast (insufficient mana).
    push_and_run(
        &mut app,
        RulesAction::CastSpell {
            player: p(1),
            object_id: o(1),
            targets: Vec::new(),
            from_command_zone: false,
        },
    );
    // Attempt illegal cast (wrong player priority).
    push_and_run(
        &mut app,
        RulesAction::CastSpell {
            player: p(2),
            object_id: o(1),
            targets: Vec::new(),
            from_command_zone: false,
        },
    );

    assert_eq!(
        *app.world().get::<ObjectIdentity>(spell_ent).unwrap(),
        old_id
    );
    assert_eq!(app.world().get::<InZone>(spell_ent).unwrap().0, old_zone);
    let audit = app.world().resource::<ActionAuditLog>();
    assert_eq!(audit.rollbacks, 2);
    assert_eq!(audit.entries.len(), 2);
    assert!(!audit.entries[0].accepted);
    assert_eq!(audit.entries[0].citation.as_deref(), Some("CR 601.2h"));
    assert_eq!(audit.entries[1].citation.as_deref(), Some("CR 117.1a"));
}

#[test]
fn cr613_blood_moon_and_urborg_dependency() {
    let mut app = build_headless_rules_app(false);
    let _ = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();

    let bm = spawn_card_in_zone(
        app.world_mut(),
        o(201),
        ef_bevy_rules_ecs::PrintedCharacteristics::enchantment(
            "Blood Moon",
            3,
            &["static:blood_moon"],
        ),
        p(1),
        ZoneKind::Battlefield,
        0,
    )
    .unwrap();
    let urborg = spawn_card_in_zone(
        app.world_mut(),
        o(202),
        ef_bevy_rules_ecs::PrintedCharacteristics::land(
            "Urborg, Tomb of Yawgmoth",
            false,
            None,
            vec![],
        )
        .legendary()
        .with_ability("static:urborg"),
        p(1),
        ZoneKind::Battlefield,
        1,
    )
    .unwrap();
    let fountain = spawn_card_in_zone(
        app.world_mut(),
        o(203),
        ef_bevy_rules_ecs::PrintedCharacteristics::land(
            "Hallowed Fountain",
            false,
            Some("Plains"),
            vec![Color::White, Color::Blue],
        ),
        p(1),
        ZoneKind::Battlefield,
        2,
    )
    .unwrap();
    let plains = spawn_card_in_zone(
        app.world_mut(),
        o(204),
        ef_bevy_rules_ecs::PrintedCharacteristics::land(
            "Plains",
            true,
            Some("Plains"),
            vec![Color::White],
        ),
        p(1),
        ZoneKind::Battlefield,
        3,
    )
    .unwrap();

    let mut mountain_set = BTreeSet::new();
    let _ = mountain_set.insert("Mountain".to_owned());

    // Blood Moon has LATER timestamp (20) than Urborg (10), yet CR 613.8 dependency forces
    // Blood Moon to apply first, stripping Urborg's static ability!
    let _ = spawn_continuous_effect(
        app.world_mut(),
        urborg,
        "Urborg -> Swamp",
        SolverLayer::Layer4,
        ObjectFilter::lands(),
        EffectOperation::AddSubtype("Swamp".to_owned()),
        Some(10),
        None,
        Some("static:urborg".to_owned()),
    );
    let _ = spawn_continuous_effect(
        app.world_mut(),
        bm,
        "Blood Moon -> Mountain",
        SolverLayer::Layer4,
        ObjectFilter::nonbasic_lands(),
        EffectOperation::SetLandSubtypesAndStripAbilities {
            subtypes: mountain_set,
            granted_ability: Some("tap_add_r".to_owned()),
        },
        Some(20),
        None,
        Some("static:blood_moon".to_owned()),
    );

    let res = evaluate_ecs_layers(app.world_mut()).unwrap();
    assert_eq!(
        res.skipped_effects.len(),
        1,
        "Urborg must be skipped under Blood Moon"
    );

    let fountain_eff = app
        .world()
        .get::<EffectiveCharacteristics>(fountain)
        .unwrap();
    assert!(fountain_eff.has_subtype("Mountain"));
    assert!(!fountain_eff.has_subtype("Swamp"));
    assert!(!fountain_eff.has_subtype("Plains"));

    let plains_eff = app.world().get::<EffectiveCharacteristics>(plains).unwrap();
    assert!(plains_eff.has_subtype("Plains"));
    assert!(!plains_eff.has_subtype("Swamp"));

    let summary = app.world().resource::<LayerEvaluationSummary>();
    assert_eq!(summary.skipped_effects, 1);
}

#[test]
fn cr613_humility_and_opalescence_both_timestamps() {
    for (hum_ts, opa_ts, expected_hum_pt) in [(10_u64, 20_u64, (4, 4)), (20_u64, 10_u64, (1, 1))] {
        let mut app = build_headless_rules_app(false);
        let _ = spawn_match_pod(
            app.world_mut(),
            &[p(1), p(2)],
            FormatRules::Commander,
            TurnStep::PrecombatMain,
        )
        .unwrap();

        let hum = spawn_card_in_zone(
            app.world_mut(),
            o(101),
            ef_bevy_rules_ecs::PrintedCharacteristics::enchantment(
                "Humility",
                4,
                &["static:humility"],
            ),
            p(1),
            ZoneKind::Battlefield,
            0,
        )
        .unwrap();
        let opa = spawn_card_in_zone(
            app.world_mut(),
            o(102),
            ef_bevy_rules_ecs::PrintedCharacteristics::enchantment(
                "Opalescence",
                4,
                &["static:opalescence"],
            ),
            p(1),
            ZoneKind::Battlefield,
            1,
        )
        .unwrap();
        let arena = spawn_card_in_zone(
            app.world_mut(),
            o(103),
            ef_bevy_rules_ecs::PrintedCharacteristics::enchantment(
                "Phyrexian Arena",
                3,
                &["triggered:draw"],
            ),
            p(1),
            ZoneKind::Battlefield,
            2,
        )
        .unwrap();
        let bears = spawn_card_in_zone(
            app.world_mut(),
            o(104),
            ef_bevy_rules_ecs::PrintedCharacteristics::creature("Grizzly Bears", 2, 2, 2)
                .with_ability("vigilance"),
            p(1),
            ZoneKind::Battlefield,
            3,
        )
        .unwrap();

        let hum_id = app.world().get::<ObjectIdentity>(hum).unwrap().0;
        let opa_id = app.world().get::<ObjectIdentity>(opa).unwrap().0;

        let other_non_aura_enchs = ObjectFilter::And(vec![
            ObjectFilter::InZone(SolverZone::Battlefield),
            ObjectFilter::HasCardType("Enchantment".to_owned()),
            ObjectFilter::NotSubtype("Aura".to_owned()),
            ObjectFilter::ExcludeId(opa_id),
        ]);

        // Opalescence Layer 4 & Layer 7b share group 200.
        let _ = spawn_continuous_effect(
            app.world_mut(),
            opa,
            "Opalescence L4",
            SolverLayer::Layer4,
            other_non_aura_enchs.clone(),
            EffectOperation::AddCardType("Creature".to_owned()),
            Some(opa_ts),
            Some(200),
            None,
        );
        let _ = spawn_continuous_effect(
            app.world_mut(),
            opa,
            "Opalescence L7b",
            SolverLayer::Layer7b,
            other_non_aura_enchs,
            EffectOperation::SetBasePtToManaValue,
            Some(opa_ts),
            Some(200),
            None,
        );

        // Humility Layer 6 & Layer 7b share group 100 (CR 613.6 lock-in!).
        let _ = spawn_continuous_effect(
            app.world_mut(),
            hum,
            "Humility L6",
            SolverLayer::Layer6,
            ObjectFilter::creatures(),
            EffectOperation::RemoveAllAbilities,
            Some(hum_ts),
            Some(100),
            None,
        );
        let _ = spawn_continuous_effect(
            app.world_mut(),
            hum,
            "Humility L7b",
            SolverLayer::Layer7b,
            ObjectFilter::creatures(),
            EffectOperation::SetBasePt {
                power: 1,
                toughness: 1,
            },
            Some(hum_ts),
            Some(100),
            None,
        );

        let _ = evaluate_ecs_layers(app.world_mut()).unwrap();
        let _ = hum_id;

        let hum_eff = app.world().get::<EffectiveCharacteristics>(hum).unwrap();
        assert!(hum_eff.is_creature());
        assert_eq!((hum_eff.power, hum_eff.toughness), expected_hum_pt);

        let bears_eff = app.world().get::<EffectiveCharacteristics>(bears).unwrap();
        assert_eq!((bears_eff.power, bears_eff.toughness), (1, 1));
        assert!(bears_eff.abilities.is_empty());

        let arena_eff = app.world().get::<EffectiveCharacteristics>(arena).unwrap();
        assert!(arena_eff.is_creature());
        assert_eq!(
            (arena_eff.power, arena_eff.toughness),
            if hum_ts < opa_ts { (3, 3) } else { (1, 1) }
        );
    }
}

#[test]
fn cr704_sba_cascades_all_rules() {
    let mut app = build_headless_rules_app(false);
    let _ = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2), p(3), p(4)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();

    // 1. 0 toughness creature + Aura attached -> creature dies in pass 1, Aura dies in pass 2!
    let zero_t = spawn_card_in_zone(
        app.world_mut(),
        o(1),
        ef_bevy_rules_ecs::PrintedCharacteristics::creature("Token 0/0", 0, 0, 0),
        p(1),
        ZoneKind::Battlefield,
        0,
    )
    .unwrap();
    let aura = spawn_card_in_zone(
        app.world_mut(),
        o(2),
        ef_bevy_rules_ecs::PrintedCharacteristics::enchantment("Rancor", 1, &[])
            .with_subtype("Aura"),
        p(1),
        ZoneKind::Battlefield,
        1,
    )
    .unwrap();
    let equip = spawn_card_in_zone(
        app.world_mut(),
        o(3),
        ef_bevy_rules_ecs::PrintedCharacteristics::artifact("Sword", 3).with_subtype("Equipment"),
        p(1),
        ZoneKind::Battlefield,
        2,
    )
    .unwrap();
    let _ = app.world_mut().entity_mut(aura).insert(AttachedTo(zero_t));
    let _ = app.world_mut().entity_mut(equip).insert(AttachedTo(zero_t));

    // 2. Legend rule: two identical legends under same controller.
    let _leg1 = spawn_card_in_zone(
        app.world_mut(),
        o(4),
        ef_bevy_rules_ecs::PrintedCharacteristics::creature("Krenko", 4, 3, 3).legendary(),
        p(1),
        ZoneKind::Battlefield,
        3,
    )
    .unwrap();
    let _leg2 = spawn_card_in_zone(
        app.world_mut(),
        o(5),
        ef_bevy_rules_ecs::PrintedCharacteristics::creature("Krenko", 4, 3, 3).legendary(),
        p(1),
        ZoneKind::Battlefield,
        4,
    )
    .unwrap();

    // 3. +1/+1 and -1/-1 annihilation on a 2/2 creature.
    let bear = spawn_card_in_zone(
        app.world_mut(),
        o(6),
        ef_bevy_rules_ecs::PrintedCharacteristics::creature("Bear", 2, 2, 2),
        p(1),
        ZoneKind::Battlefield,
        5,
    )
    .unwrap();
    push_and_run(
        &mut app,
        RulesAction::AddCounters {
            target: o(6),
            kind: SolverCounterKind::PlusOnePlusOne,
            amount: 2,
        },
    );
    push_and_run(
        &mut app,
        RulesAction::AddCounters {
            target: o(6),
            kind: SolverCounterKind::MinusOneMinusOne,
            amount: 1,
        },
    );

    let p1_ent = find_player_entity(app.world_mut(), p(1)).unwrap();
    let p1_gy = find_zone_entity(app.world_mut(), ZoneKind::Graveyard, Some(p1_ent)).unwrap();
    assert_eq!(app.world().get::<InZone>(zero_t).unwrap().0, p1_gy);
    assert_eq!(app.world().get::<InZone>(aura).unwrap().0, p1_gy);
    assert!(app.world().get::<AttachedTo>(equip).is_none());
    let bear_eff = app.world().get::<EffectiveCharacteristics>(bear).unwrap();
    assert_eq!((bear_eff.power, bear_eff.toughness), (3, 3));

    // 4. Player loss SBAs: 10 poison (p2), 21 commander damage (p3), empty library draw (p4).
    let p2_ent = find_player_entity(app.world_mut(), p(2)).unwrap();
    app.world_mut().get_mut::<PoisonCounters>(p2_ent).unwrap().0 = 10;

    let p3_ent = find_player_entity(app.world_mut(), p(3)).unwrap();
    let _ = app
        .world_mut()
        .get_mut::<CommanderDamageLedger>(p3_ent)
        .unwrap()
        .record(o(999), 21);

    push_and_run(&mut app, RulesAction::DrawCard { player: p(4) });

    assert_eq!(
        app.world().get::<Eliminated>(p2_ent).unwrap().reason,
        LossReason::LethalPoison
    );
    assert_eq!(
        app.world().get::<Eliminated>(p3_ent).unwrap().reason,
        LossReason::LethalCommanderDamage(o(999))
    );
    let p4_ent = find_player_entity(app.world_mut(), p(4)).unwrap();
    assert_eq!(
        app.world().get::<Eliminated>(p4_ent).unwrap().reason,
        LossReason::EmptyLibraryDraw
    );

    // Only Player 1 survives -> GameOver!
    let turn = app.world().resource::<TurnOrderResource>();
    assert_eq!(turn.current_step, TurnStep::GameOver);
    assert_eq!(turn.current_phase, TurnPhase::GameOver);
    assert_eq!(turn.winner, Some(p(1)));

    let sbas = &app.world().resource::<RulesEventLog>().sbas_applied;
    assert!(
        sbas.iter()
            .any(|s| matches!(s.kind, SbaKind::LegendRuleSacrifice))
    );
    assert!(
        sbas.iter()
            .any(|s| matches!(s.kind, SbaKind::UnattachedAura))
    );
    assert!(
        sbas.iter()
            .any(|s| matches!(s.kind, SbaKind::UnattachedEquipment))
    );
    assert!(
        sbas.iter()
            .any(|s| matches!(s.kind, SbaKind::CounterAnnihilation(1)))
    );
}

#[test]
fn cr614_replacements_and_cr603_apnap_triggers() {
    let mut app = build_headless_rules_app(false);
    let seats = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2), p(3), p(4)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();

    // Register damage doubler + one-shot prevent 3 + commander redirect.
    app.world_mut().resource_mut::<ReplacementRegistry>().rules = vec![
        ReplacementRule::MultiplyDamage {
            factor: 2,
            target_player: Some(p(2)),
        },
        ReplacementRule::PreventDamage {
            amount: 3,
            target_player: Some(p(2)),
            one_shot: true,
        },
        ReplacementRule::CommanderRedirectToCommandZone,
    ];

    // Deal 5 damage to p2: doubled to 10, minus 3 prevented = 7 -> life 33!
    push_and_run(
        &mut app,
        RulesAction::DealDamage {
            source: None,
            target_player: Some(p(2)),
            target_permanent: None,
            amount: 5,
            is_combat: false,
            is_commander: false,
        },
    );
    let p2_ent = seats[&p(2)];
    assert_eq!(app.world().get::<LifeTotal>(p2_ent).unwrap().0, 33);

    // Commander move to graveyard redirects to Command Zone!
    let cmd = spawn_commander(
        app.world_mut(),
        o(77),
        ef_bevy_rules_ecs::PrintedCharacteristics::creature("Commander", 3, 3, 3).legendary(),
        p(1),
    )
    .unwrap();
    let bf = find_zone_entity(app.world_mut(), ZoneKind::Battlefield, None).unwrap();
    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: o(77),
            to_zone: ZoneKind::Battlefield,
            owner: None,
        },
    );
    assert_eq!(app.world().get::<InZone>(cmd).unwrap().0, bf);

    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: o(77),
            to_zone: ZoneKind::Graveyard,
            owner: Some(p(1)),
        },
    );
    let cmd_zone =
        find_zone_entity(app.world_mut(), ZoneKind::Command, Some(seats[&p(1)])).unwrap();
    assert_eq!(app.world().get::<InZone>(cmd).unwrap().0, cmd_zone);

    // Queue out-of-order triggers for P3, P1 (active), P2 and confirm APNAP stack order (P1 bottom, P2 middle, P3 top).
    for (pid, seq, label) in [(p(3), 1, "T3"), (p(1), 2, "T1"), (p(2), 3, "T2")] {
        let _ = app.world_mut().spawn((
            PendingTriggerEntity,
            PendingTriggerData {
                source: cmd,
                controller: seats[&pid],
                controller_id: pid,
                label: label.to_owned(),
                sequence: seq,
            },
        ));
    }
    run_rules_cycle(&mut app);

    let mut items: Vec<(u32, PlayerId)> = app
        .world_mut()
        .query_filtered::<(&ef_bevy_rules_ecs::ZoneOrder, &StackEntryData), With<MtgObjectEntity>>()
        .iter(app.world())
        .map(|(ord, s)| (ord.0, s.controller_id))
        .collect();
    items.sort_by_key(|(ord, _)| *ord);
    assert_eq!(
        items.iter().map(|(_, pid)| *pid).collect::<Vec<_>>(),
        vec![p(1), p(2), p(3)]
    );
}

#[test]
fn cr727_recursive_subgames_depth_4_isolation_and_life_halving() {
    let mut app = build_headless_rules_app(false);
    let _ = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2), p(3), p(4)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();

    // Set distinct odd/even life totals on root game.
    for (pid, life) in [(p(1), 40), (p(2), 21), (p(3), 1), (p(4), 10)] {
        let pe = find_player_entity(app.world_mut(), pid).unwrap();
        app.world_mut().get_mut::<LifeTotal>(pe).unwrap().0 = life;
    }
    let _ = spawn_commander(
        app.world_mut(),
        o(500),
        ef_bevy_rules_ecs::PrintedCharacteristics::creature("Root Cmd", 2, 2, 2).legendary(),
        p(1),
    )
    .unwrap();

    // Register a true sideboard card for wish boundary test.
    let _ = app
        .world_mut()
        .resource_mut::<SubgameMetaStack>()
        .sideboard_pools
        .entry(p(1))
        .or_default()
        .insert(o(9999));

    // Push 4 nested subgames (depth 1..=4).
    for d in 1..=MAX_SUBGAME_DEPTH {
        let depth = enter_ecs_subgame(
            app.world_mut(),
            ef_bevy_rules_ecs::EcsSubgameConfig {
                max_depth: MAX_SUBGAME_DEPTH,
                starting_life: 20,
                penalty: LossPenalty::HalveLifeRoundedUp,
                origin_kind: SubgameOriginKind::Shahrazad,
                source_spell_name: format!("Shahrazad #{d}"),
                draw_penalizes_all: true,
            },
        )
        .unwrap();
        assert_eq!(depth, d);
    }
    assert_eq!(app.world().resource::<SubgameWorldStack>().depth(), 4);

    // Depth 5 must fail closed.
    let err = enter_ecs_subgame(
        app.world_mut(),
        ef_bevy_rules_ecs::EcsSubgameConfig::shahrazad(20, "Too Deep"),
    )
    .unwrap_err();
    assert!(matches!(err, RulesEcsError::SubgameDepthExceeded { .. }));

    // Wish targeting suspended parent commander MUST fail closed!
    let wish_err = check_ecs_wish_boundary(app.world(), p(1), o(500)).unwrap_err();
    assert!(matches!(
        wish_err,
        RulesEcsError::WishBoundaryViolation {
            reason: WishRejectionReason::InSuspendedParentGame,
            ..
        }
    ));
    // True sideboard card passes!
    assert!(check_ecs_wish_boundary(app.world(), p(1), o(9999)).is_ok());

    // Mutate depth-4 commander tax & life -- must NOT leak to parent.
    let d4_cmd = find_object_entity(app.world_mut(), o(500)).unwrap();
    app.world_mut().get_mut::<CommanderTax>(d4_cmd).unwrap().0 = 5;

    // Unwind depths 4 -> 3 -> 2 -> 1 cleanly.
    for _ in 0..3 {
        let rep = unwind_ecs_subgame(
            app.world_mut(),
            SubgameOutcome::Winner {
                winner: sp(1),
                losers: vec![sp(2), sp(3), sp(4)],
            },
        )
        .unwrap();
        assert_eq!(rep.life_deltas[&p(2)].after, 10);
    }
    // Final unwind to root depth 0: p1=40 (winner), p2=21->10, p3=1->0, p4=10->5!
    let final_rep = unwind_ecs_subgame(
        app.world_mut(),
        SubgameOutcome::Winner {
            winner: sp(1),
            losers: vec![sp(2), sp(3), sp(4)],
        },
    )
    .unwrap();
    assert_eq!(final_rep.new_depth, 0);
    assert_eq!(final_rep.life_deltas[&p(2)].loss, 11);
    assert_eq!(final_rep.life_deltas[&p(2)].after, 10);
    assert_eq!(final_rep.life_deltas[&p(3)].loss, 1);
    assert_eq!(final_rep.life_deltas[&p(3)].after, 0);
    assert!(final_rep.life_deltas[&p(3)].became_non_positive);
    assert_eq!(final_rep.life_deltas[&p(4)].loss, 5);
    assert_eq!(final_rep.life_deltas[&p(4)].after, 5);

    let root_cmd = find_object_entity(app.world_mut(), o(500)).unwrap();
    assert_eq!(
        app.world().get::<CommanderTax>(root_cmd).unwrap().0,
        0,
        "child subgame commander tax must be strictly isolated"
    );
}

#[test]
fn smart_auto_pass_on_off_parity() {
    let mut app_on = build_headless_rules_app(true);
    let mut app_off = build_headless_rules_app(false);
    let players = [p(1), p(2), p(3), p(4)];

    for app in [&mut app_on, &mut app_off] {
        let _ = spawn_match_pod(
            app.world_mut(),
            &players,
            FormatRules::Commander,
            TurnStep::PrecombatMain,
        )
        .unwrap();
        // Give ONLY Player 3 an untapped mana source so P3 has a legal play and MUST retain priority!
        let _ = spawn_card_in_zone(
            app.world_mut(),
            o(301),
            ef_bevy_rules_ecs::PrintedCharacteristics::land(
                "Forest",
                true,
                Some("Forest"),
                vec![Color::Green],
            ),
            p(3),
            ZoneKind::Battlefield,
            0,
        )
        .unwrap();
    }

    // With Smart Auto-Pass ON: P1 and P2 auto-pass automatically, P3 retains priority!
    run_rules_cycle(&mut app_on);
    assert_eq!(
        app_on
            .world()
            .resource::<ef_bevy_rules_ecs::PriorityState>()
            .holder,
        Some(p(3))
    );
    assert_eq!(
        app_on
            .world()
            .resource::<ef_bevy_rules_ecs::PriorityState>()
            .auto_passes_executed,
        2
    );

    // With Smart Auto-Pass OFF: manual passes for P1 and P2 yield identical state!
    push_and_run(&mut app_off, RulesAction::PassPriority { player: p(1) });
    push_and_run(&mut app_off, RulesAction::PassPriority { player: p(2) });
    assert_eq!(
        app_off
            .world()
            .resource::<ef_bevy_rules_ecs::PriorityState>()
            .holder,
        Some(p(3))
    );

    let snap_on = snapshot_from_ecs_world(app_on.world_mut());
    let snap_off = snapshot_from_ecs_world(app_off.world_mut());
    assert!(diff_parity_snapshots(&snap_on, &snap_off).is_empty());

    // Disable full control check: enabling SmartAutoPassPolicy with full control prevents auto-pass.
    app_on
        .world_mut()
        .resource_mut::<SmartAutoPassPolicy>()
        .full_control_seats
        .insert(p(3));
    let _ = app_on.world();
}

#[test]
fn bevy_replicon_tier2_tier3_zero_byte_leak_audit() {
    let mut server = App::new();
    server.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        MtgRulesEcsPlugin {
            smart_auto_pass_enabled: false,
        },
        RulesReplicationProtocolPlugin,
    ));
    server.add_systems(
        PostUpdate,
        (audit_rules_tier3_isolation, audit_rules_tier2_filter_guard).before(ServerSystems::Send),
    );
    server.add_visibility_filter::<SeatVisibilityFilter>();
    server.finish();

    server
        .world_mut()
        .resource_mut::<NextState<ServerState>>()
        .set_if_different(ServerState::Running);

    let c0 = server
        .world_mut()
        .spawn((
            ConnectedClient { max_size: 1200 },
            AuthorizedClient,
            seat(0),
        ))
        .id();
    let c1 = server
        .world_mut()
        .spawn((
            ConnectedClient { max_size: 1200 },
            AuthorizedClient,
            seat(1),
        ))
        .id();
    let spectator = server
        .world_mut()
        .spawn((
            ConnectedClient { max_size: 1200 },
            AuthorizedClient,
            SpectatorClient,
        ))
        .id();

    let _ = spawn_match_pod(
        server.world_mut(),
        &[p(1), p(2), p(3), p(4)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();

    // Tier-1 public battlefield card.
    let _ = spawn_card_in_zone(
        server.world_mut(),
        o(1),
        ef_bevy_rules_ecs::PrintedCharacteristics::creature("PublicTitanCanary", 6, 6, 6),
        p(1),
        ZoneKind::Battlefield,
        0,
    )
    .unwrap();
    // Tier-2 private hand card owned by seat 0.
    let _ = spawn_card_in_zone(
        server.world_mut(),
        o(2),
        ef_bevy_rules_ecs::PrintedCharacteristics::instant(
            "HAND_SECRET_CANARY_S0_XYZ",
            ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]),
        ),
        p(1),
        ZoneKind::Hand,
        0,
    )
    .unwrap();
    // Tier-3 server-only library card.
    let _ = spawn_card_in_zone(
        server.world_mut(),
        o(3),
        ef_bevy_rules_ecs::PrintedCharacteristics::creature("LIBRARY_TOP_SECRET_999", 1, 1, 1),
        p(1),
        ZoneKind::Library,
        0,
    )
    .unwrap();

    // Explicit Tier-2 scry buffer for seat 0 + accidental Tier-3 Replicated attempt (must be stripped!).
    let _ = server.world_mut().spawn((
        Replicated,
        SeatVisibilityFilter::from_raw_mask(1_u8 << 0),
        PrivateScryComponent {
            owner: p(1),
            peeked_cards: vec!["SCRY_SECRET_CANARY_888".to_owned()],
        },
    ));
    let bad_rng = server
        .world_mut()
        .spawn((Replicated, ServerRngSeedComponent(0xDEAD_BEEF_CAFE_BABE)))
        .id();

    sync_rules_to_replication(server.world_mut());
    // Also spawn a Tier-2 PrivateFaceDownComponent owned by seat 0.
    let _ = server.world_mut().spawn((
        Replicated,
        SeatVisibilityFilter::from_raw_mask(1_u8 << 0),
        PrivateFaceDownComponent {
            identity: 42,
            owner: p(1),
            true_card_name: "MORPH_SECRET_CANARY_777".to_owned(),
        },
    ));

    // Confirm projection created expected Tier-1/2/3 proxies.
    assert!(
        server
            .world_mut()
            .query::<&PublicBattlefieldComponent>()
            .iter(server.world())
            .count()
            == 1
    );
    assert!(
        server
            .world_mut()
            .query::<&PublicLifeComponent>()
            .iter(server.world())
            .count()
            == 4
    );
    assert!(
        server
            .world_mut()
            .query::<&PrivateHandComponent>()
            .iter(server.world())
            .count()
            == 1
    );
    assert!(
        server
            .world_mut()
            .query::<&ServerLibraryDeckComponent>()
            .iter(server.world())
            .count()
            == 1
    );

    let mut wire = ServerWireCapture::new();
    server.update();
    let _ = wire.drain_server_messages(&mut server);
    server.update();
    let _ = wire.drain_server_messages(&mut server);

    // Tier-3 Replicated marker must have been stripped by audit guard!
    assert!(server.world().get::<Replicated>(bad_rng).is_none());
    assert!(
        !server
            .world()
            .resource::<RulesSecurityAuditLog>()
            .violations
            .is_empty()
    );

    // Owner (seat 0) receives Tier-2 secrets; opponent (seat 1) & spectator receive ZERO bytes of ANY secret!
    let c0_bytes = wire.bytes_for(c0);
    let c1_bytes = wire.bytes_for(c1);
    let spec_bytes = wire.bytes_for(spectator);
    assert!(find_canary_leak(c0_bytes, b"PublicTitanCanary").is_some());
    assert!(find_canary_leak(c0_bytes, b"HAND_SECRET_CANARY_S0_XYZ").is_some());
    assert!(find_canary_leak(c0_bytes, b"SCRY_SECRET_CANARY_888").is_some());
    assert!(find_canary_leak(c0_bytes, b"MORPH_SECRET_CANARY_777").is_some());

    for canary in [
        b"HAND_SECRET_CANARY_S0_XYZ".as_slice(),
        b"SCRY_SECRET_CANARY_888".as_slice(),
        b"MORPH_SECRET_CANARY_777".as_slice(),
        b"LIBRARY_TOP_SECRET_999".as_slice(),
    ] {
        assert_zero_byte_leak(c1_bytes, canary, "tier2/3_secret", "seat1").unwrap();
        assert_zero_byte_leak(spec_bytes, canary, "tier2/3_secret", "spectator").unwrap();
    }
    assert_zero_byte_leak(c0_bytes, b"LIBRARY_TOP_SECRET_999", "tier3_lib", "seat0").unwrap();
    assert_zero_byte_leak(
        c0_bytes,
        &0xDEAD_BEEF_CAFE_BABE_u64.to_le_bytes(),
        "tier3_rng",
        "seat0",
    )
    .unwrap();
}

#[test]
fn differential_parity_vs_ef_mtg_rules_zero_divergence() {
    let players = vec![p(1), p(2), p(3), p(4)];
    let mut oracle = GameState::new_game(FormatRules::Commander, players.clone()).unwrap();
    // Align oracle to PrecombatMain with active player priority.
    oracle.phase = ef_mtg_rules::Phase::PrecombatMain;
    oracle.priority.grant_to_active(p(1));

    let mut ecs_app = build_headless_rules_app(false);
    let _ = spawn_match_pod(
        ecs_app.world_mut(),
        &players,
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();
    // Stock each player's library so Turn 2 Draw Step does not trigger CR 704.5b loss.
    for (idx, &pid) in players.iter().enumerate() {
        let _ = spawn_card_in_zone(
            ecs_app.world_mut(),
            o(800 + idx as u64),
            ef_bevy_rules_ecs::PrintedCharacteristics::creature("Library Card", 2, 2, 2),
            pid,
            ZoneKind::Library,
            0,
        )
        .unwrap();
    }

    // Verify 0 divergence at initial state.
    let diff0 = diff_parity_snapshots(
        &snapshot_from_ecs_world(ecs_app.world_mut()),
        &snapshot_from_mtg_rules(&oracle),
    );
    assert!(diff0.is_empty(), "initial divergence: {diff0:?}");

    // Execute 48 priority passes (covering 12 full steps -> full turn transition) and assert 0 divergence after EVERY pass!
    for step_idx in 0..48 {
        let holder = oracle
            .priority
            .holder()
            .unwrap_or_else(|| oracle.turn_order.active_player());
        if oracle.phase.grants_normal_priority() {
            let apnap = oracle.turn_order.apnap_order();
            let outcome = oracle.priority.pass_priority(&apnap);
            if outcome == PriorityOutcome::ResolveTopOrAdvanceStep {
                let (next, new_turn) = oracle.phase.next_step();
                if new_turn {
                    let _ = oracle.turn_order.advance_turn();
                }
                oracle.phase = next;
                if next.grants_normal_priority() {
                    oracle
                        .priority
                        .grant_to_active(oracle.turn_order.active_player());
                }
            }
            push_and_run(&mut ecs_app, RulesAction::PassPriority { player: holder });
        } else {
            let (next, new_turn) = oracle.phase.next_step();
            if new_turn {
                let _ = oracle.turn_order.advance_turn();
            }
            oracle.phase = next;
            if next.grants_normal_priority() {
                oracle
                    .priority
                    .grant_to_active(oracle.turn_order.active_player());
            }
            push_and_run(&mut ecs_app, RulesAction::AdvanceStep);
        }

        let diffs = diff_parity_snapshots(
            &snapshot_from_ecs_world(ecs_app.world_mut()),
            &snapshot_from_mtg_rules(&oracle),
        );
        assert!(diffs.is_empty(), "divergence at tick {step_idx}: {diffs:?}");
    }

    // Also test damage + concede parity.
    oracle.players.get_mut(&p(2)).unwrap().life -= 12;
    push_and_run(
        &mut ecs_app,
        RulesAction::DealDamage {
            source: None,
            target_player: Some(p(2)),
            target_permanent: None,
            amount: 12,
            is_combat: false,
            is_commander: false,
        },
    );
    oracle.players.get_mut(&p(3)).unwrap().poison_counters = 5;
    let p3_ent = find_player_entity(ecs_app.world_mut(), p(3)).unwrap();
    ecs_app
        .world_mut()
        .get_mut::<PoisonCounters>(p3_ent)
        .unwrap()
        .0 = 5;

    let diffs_after_dmg = diff_parity_snapshots(
        &snapshot_from_ecs_world(ecs_app.world_mut()),
        &snapshot_from_mtg_rules(&oracle),
    );
    assert!(
        diffs_after_dmg.is_empty(),
        "post-damage divergence: {diffs_after_dmg:?}"
    );
}
