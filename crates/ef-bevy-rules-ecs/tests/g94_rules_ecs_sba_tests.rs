#![forbid(unsafe_code)]

use bevy::prelude::*;
use ef_bevy_rules_ecs::{
    ActionQueue, CommanderDamageLedger, Controller, Eliminated, InZone, LegendRuleChoices,
    LifeTotal, PrintedCharacteristics, ReplacementRegistry, ReplacementRule, RulesAction,
    RulesEventLog, SbaKind, SwarmRulesStats, TokenEntity, TokenEquivalenceKey, TokenMutation,
    TokenStackCount, TokenSwarmRegistry, TurnStep, build_headless_rules_app, find_player_entity,
    find_zone_entity, run_rules_cycle, spawn_card_in_zone, spawn_commander, spawn_match_pod,
    spawn_token_in_zone, spawn_token_swarm_bucket, split_token_swarm_bucket,
};
use ef_mtg_rules::{FormatRules, LossReason, ObjectId, PlayerId, ZoneKind};

fn p(n: u32) -> PlayerId {
    PlayerId(n)
}

fn o(n: u64) -> ObjectId {
    ObjectId(n)
}

fn push_and_run(app: &mut App, action: RulesAction) {
    app.world_mut().resource_mut::<ActionQueue>().push(action);
    run_rules_cycle(app);
}

#[test]
fn cr704_5d_tokens_in_non_battlefield_zones_cease_while_battlefield_persists() {
    let mut app = build_headless_rules_app(false);
    let seats = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();

    // Battlefield token must persist across SBA ticks.
    let bf_token = spawn_token_in_zone(
        app.world_mut(),
        o(1),
        PrintedCharacteristics::creature("Soldier Token", 0, 1, 1),
        p(1),
        ZoneKind::Battlefield,
        0,
    )
    .unwrap();
    // Tokens in graveyard, exile, and hand must cease to exist (CR 704.5d).
    let gy_token = spawn_token_in_zone(
        app.world_mut(),
        o(2),
        PrintedCharacteristics::creature("Spirit Token", 0, 1, 1),
        p(1),
        ZoneKind::Graveyard,
        0,
    )
    .unwrap();
    let exile_token = spawn_token_in_zone(
        app.world_mut(),
        o(3),
        PrintedCharacteristics::creature("Treasure Token", 0, 1, 1),
        p(1),
        ZoneKind::Exile,
        0,
    )
    .unwrap();
    let hand_token = spawn_token_in_zone(
        app.world_mut(),
        o(4),
        PrintedCharacteristics::creature("Goblin Token", 0, 1, 1),
        p(2),
        ZoneKind::Hand,
        0,
    )
    .unwrap();

    // Non-token cards in graveyard and hand must NOT be affected.
    let gy_card = spawn_card_in_zone(
        app.world_mut(),
        o(5),
        PrintedCharacteristics::creature("Real Creature", 2, 2, 2),
        p(1),
        ZoneKind::Graveyard,
        1,
    )
    .unwrap();
    let hand_card = spawn_card_in_zone(
        app.world_mut(),
        o(6),
        PrintedCharacteristics::creature("Real Hand Card", 3, 3, 3),
        p(2),
        ZoneKind::Hand,
        1,
    )
    .unwrap();

    run_rules_cycle(&mut app);

    let bf_zone = find_zone_entity(app.world_mut(), ZoneKind::Battlefield, None).unwrap();
    let p1_gy = find_zone_entity(app.world_mut(), ZoneKind::Graveyard, Some(seats[&p(1)])).unwrap();
    let p2_hand = find_zone_entity(app.world_mut(), ZoneKind::Hand, Some(seats[&p(2)])).unwrap();

    assert_eq!(app.world().get::<InZone>(bf_token).unwrap().0, bf_zone);
    assert!(app.world().get_entity(gy_token).is_err());
    assert!(app.world().get_entity(exile_token).is_err());
    assert!(app.world().get_entity(hand_token).is_err());

    assert_eq!(app.world().get::<InZone>(gy_card).unwrap().0, p1_gy);
    assert_eq!(app.world().get::<InZone>(hand_card).unwrap().0, p2_hand);

    let ceased_zones: Vec<ZoneKind> = app
        .world()
        .resource::<RulesEventLog>()
        .sbas_applied
        .iter()
        .filter_map(|evt| match evt.kind {
            SbaKind::TokenCeasedToExist(zone_kind) => Some(zone_kind),
            _ => None,
        })
        .collect();
    assert_eq!(ceased_zones.len(), 3);
    assert!(ceased_zones.contains(&ZoneKind::Graveyard));
    assert!(ceased_zones.contains(&ZoneKind::Exile));
    assert!(ceased_zones.contains(&ZoneKind::Hand));
}

#[test]
fn cr704_5j_per_controller_legend_rule_keeps_chosen_and_routes_to_owner_gy() {
    let mut app = build_headless_rules_app(false);
    let seats = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2), p(3)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();

    let bf_zone = find_zone_entity(app.world_mut(), ZoneKind::Battlefield, None).unwrap();
    let p2_gy = find_zone_entity(app.world_mut(), ZoneKind::Graveyard, Some(seats[&p(2)])).unwrap();

    // P1 owns and controls older Krenko o(10).
    let p1_krenko = spawn_card_in_zone(
        app.world_mut(),
        o(10),
        PrintedCharacteristics::creature("Krenko, Mob Boss", 4, 3, 3).legendary(),
        p(1),
        ZoneKind::Battlefield,
        0,
    )
    .unwrap();
    // P2 owns newer Krenko o(11), stolen by P1 (so Controller = P1, Owner = P2).
    let stolen_krenko = spawn_card_in_zone(
        app.world_mut(),
        o(11),
        PrintedCharacteristics::creature("Krenko, Mob Boss", 4, 3, 3).legendary(),
        p(2),
        ZoneKind::Battlefield,
        1,
    )
    .unwrap();
    app.world_mut()
        .get_mut::<Controller>(stolen_krenko)
        .unwrap()
        .0 = seats[&p(1)];

    // P2 also controls their own Krenko o(12) -> must NOT collide with P1's Krenkos.
    let p2_krenko = spawn_card_in_zone(
        app.world_mut(),
        o(12),
        PrintedCharacteristics::creature("Krenko, Mob Boss", 4, 3, 3).legendary(),
        p(2),
        ZoneKind::Battlefield,
        2,
    )
    .unwrap();

    // Without an explicit choice, default keeps newest timestamp; here P1 explicitly chooses o(10).
    let _ = app
        .world_mut()
        .resource_mut::<LegendRuleChoices>()
        .keep_by_name
        .insert((p(1), "Krenko, Mob Boss".to_owned()), o(10));

    // Also test simultaneous player-loss SBAs (life <= 0 AND commander damage >= 21) on P3.
    let p3_ent = find_player_entity(app.world_mut(), p(3)).unwrap();
    app.world_mut().get_mut::<LifeTotal>(p3_ent).unwrap().0 = 0;
    let _ = app
        .world_mut()
        .get_mut::<CommanderDamageLedger>(p3_ent)
        .unwrap()
        .record(o(99), 21);

    run_rules_cycle(&mut app);

    // P1 kept older chosen o(10); stolen o(11) went to its OWNER'S (P2's) graveyard; P2's o(12) persists!
    assert_eq!(app.world().get::<InZone>(p1_krenko).unwrap().0, bf_zone);
    assert_eq!(app.world().get::<InZone>(stolen_krenko).unwrap().0, p2_gy);
    assert_eq!(app.world().get::<InZone>(p2_krenko).unwrap().0, bf_zone);

    // Choice was consumed cleanly after resolution.
    assert!(
        app.world()
            .resource::<LegendRuleChoices>()
            .keep_by_name
            .is_empty()
    );

    // P3 is eliminated AND both simultaneous loss reasons were emitted via check_all_player_loss_sbas.
    assert_eq!(
        app.world().get::<Eliminated>(p3_ent).unwrap().reason,
        LossReason::ZeroOrLessLife
    );
    let p3_losses: Vec<LossReason> = app
        .world()
        .resource::<RulesEventLog>()
        .sbas_applied
        .iter()
        .filter(|evt| evt.entity == p3_ent)
        .filter_map(|evt| match evt.kind {
            SbaKind::PlayerLoses(reason) => Some(reason),
            _ => None,
        })
        .collect();
    assert!(p3_losses.contains(&LossReason::ZeroOrLessLife));
    assert!(p3_losses.contains(&LossReason::LethalCommanderDamage(o(99))));
    assert!(
        app.world()
            .resource::<RulesEventLog>()
            .sbas_applied
            .iter()
            .any(|evt| evt.entity == stolen_krenko && evt.kind == SbaKind::LegendRuleSacrifice)
    );
}

#[test]
fn cr903_9b_commander_hand_library_redirect_vs_cr903_9a_default() {
    let mut app = build_headless_rules_app(false);
    let seats = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();

    let cmd1 = spawn_commander(
        app.world_mut(),
        o(71),
        PrintedCharacteristics::creature("Commander One", 3, 3, 3).legendary(),
        p(1),
    )
    .unwrap();
    let cmd2 = spawn_commander(
        app.world_mut(),
        o(72),
        PrintedCharacteristics::creature("Commander Two", 3, 3, 3).legendary(),
        p(2),
    )
    .unwrap();

    let p1_cmd = find_zone_entity(app.world_mut(), ZoneKind::Command, Some(seats[&p(1)])).unwrap();
    let p1_hand = find_zone_entity(app.world_mut(), ZoneKind::Hand, Some(seats[&p(1)])).unwrap();
    let p1_lib = find_zone_entity(app.world_mut(), ZoneKind::Library, Some(seats[&p(1)])).unwrap();
    let p2_hand = find_zone_entity(app.world_mut(), ZoneKind::Hand, Some(seats[&p(2)])).unwrap();

    // 1. Default CR 903.9a only: Graveyard/Exile redirect to Command, Hand/Library do NOT.
    app.world_mut().resource_mut::<ReplacementRegistry>().rules =
        vec![ReplacementRule::CommanderRedirectToCommandZone];
    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: o(71),
            to_zone: ZoneKind::Battlefield,
            owner: None,
        },
    );
    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: o(71),
            to_zone: ZoneKind::Exile,
            owner: Some(p(1)),
        },
    );
    assert_eq!(app.world().get::<InZone>(cmd1).unwrap().0, p1_cmd);

    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: o(71),
            to_zone: ZoneKind::Hand,
            owner: Some(p(1)),
        },
    );
    assert_eq!(app.world().get::<InZone>(cmd1).unwrap().0, p1_hand);

    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: o(71),
            to_zone: ZoneKind::Library,
            owner: Some(p(1)),
        },
    );
    assert_eq!(app.world().get::<InZone>(cmd1).unwrap().0, p1_lib);

    // 2. CR 903.9b present with owner_opts_in = false: still lands in Hand unchanged.
    app.world_mut()
        .resource_mut::<ReplacementRegistry>()
        .rules
        .push(ReplacementRule::CommanderRedirectHandOrLibrary {
            owner: Some(p(1)),
            owner_opts_in: false,
        });
    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: o(71),
            to_zone: ZoneKind::Hand,
            owner: Some(p(1)),
        },
    );
    assert_eq!(app.world().get::<InZone>(cmd1).unwrap().0, p1_hand);

    // 3. CR 903.9b opted in for P1: BOTH Hand and Library redirect repeatedly to Command,
    //    while P2's commander is unaffected and still moves to P2's Hand.
    app.world_mut().resource_mut::<ReplacementRegistry>().rules = vec![
        ReplacementRule::CommanderRedirectToCommandZone,
        ReplacementRule::CommanderRedirectHandOrLibrary {
            owner: Some(p(1)),
            owner_opts_in: true,
        },
    ];
    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: o(71),
            to_zone: ZoneKind::Battlefield,
            owner: None,
        },
    );
    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: o(71),
            to_zone: ZoneKind::Hand,
            owner: Some(p(1)),
        },
    );
    assert_eq!(app.world().get::<InZone>(cmd1).unwrap().0, p1_cmd);

    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: o(71),
            to_zone: ZoneKind::Battlefield,
            owner: None,
        },
    );
    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: o(71),
            to_zone: ZoneKind::Library,
            owner: Some(p(1)),
        },
    );
    assert_eq!(app.world().get::<InZone>(cmd1).unwrap().0, p1_cmd);

    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: o(72),
            to_zone: ZoneKind::Hand,
            owner: Some(p(2)),
        },
    );
    assert_eq!(app.world().get::<InZone>(cmd2).unwrap().0, p2_hand);
}

#[test]
fn hundred_thousand_token_swarm_sba_sweep_o_buckets_exact_count() {
    let mut app = build_headless_rules_app(false);
    let _ = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();

    // 97,500 Insect tokens + 2,500 Saproling tokens = 100,000 logical tokens across 2 ECS entities!
    let insect_key = TokenEquivalenceKey::new_token(0x1001, p(1).0, p(1).0);
    let saproling_key = TokenEquivalenceKey::new_token(0x1002, p(1).0, p(1).0);

    let (insect_ent, insect_bucket_id) = spawn_token_swarm_bucket(
        app.world_mut(),
        o(1001),
        PrintedCharacteristics::creature("Insect Token", 0, 1, 1),
        p(1),
        insect_key,
        97_500,
    )
    .unwrap();
    let (_sap_ent, _sap_bucket_id) = spawn_token_swarm_bucket(
        app.world_mut(),
        o(1002),
        PrintedCharacteristics::creature("Saproling Token", 0, 1, 1),
        p(1),
        saproling_key,
        2_500,
    )
    .unwrap();

    // CoW split 1: 37 Insect tokens take lethal damage (CR 704.5g).
    let _ = split_token_swarm_bucket(
        app.world_mut(),
        insect_bucket_id,
        37,
        TokenMutation::AddDamage(3),
    )
    .unwrap();
    // CoW split 2: 1,250 Insect tokens get a -1/-1 counter (CR 704.5f).
    let _ = split_token_swarm_bucket(
        app.world_mut(),
        insect_bucket_id,
        1_250,
        TokenMutation::AddMinusOneCounters(1),
    )
    .unwrap();

    // Verify O(buckets) representation: strictly 4 ECS TokenEntities for 100,000 tokens!
    let entity_count_before = app
        .world_mut()
        .query_filtered::<Entity, With<TokenEntity>>()
        .iter(app.world())
        .count();
    assert_eq!(entity_count_before, 4);
    assert_eq!(
        app.world()
            .resource::<TokenSwarmRegistry>()
            .total_token_count(),
        100_000
    );

    // Bounce the 2,500 Saproling bucket to Hand -> CR 704.5d ceases it to exist on SBA tick,
    // while CR 704.5f/g destroy 37 + 1,250 = 1,287 Insect tokens (total removed = 3,787).
    push_and_run(
        &mut app,
        RulesAction::MoveZone {
            object_id: o(1002),
            to_zone: ZoneKind::Hand,
            owner: Some(p(1)),
        },
    );

    let expected_surviving = 100_000_u64 - 37 - 1_250 - 2_500;
    assert_eq!(expected_surviving, 96_213);

    // Only 1 TokenEntity survives on the battlefield with the exact remaining count.
    let entity_count_after = app
        .world_mut()
        .query_filtered::<Entity, With<TokenEntity>>()
        .iter(app.world())
        .count();
    assert_eq!(entity_count_after, 1);
    assert_eq!(
        app.world().get::<TokenStackCount>(insect_ent).unwrap().0,
        expected_surviving
    );

    let stats = app.world().resource::<SwarmRulesStats>().clone();
    assert_eq!(stats.distinct_buckets, 1);
    assert_eq!(stats.total_tokens, expected_surviving);
    assert_eq!(stats.sba_buckets_destroyed, 3);
    assert_eq!(stats.sba_tokens_destroyed, 3_787);

    let sbas = &app.world().resource::<RulesEventLog>().sbas_applied;
    assert!(
        sbas.iter()
            .any(|e| e.kind == SbaKind::TokenCeasedToExist(ZoneKind::Hand))
    );
    assert!(
        sbas.iter()
            .any(|e| e.kind == SbaKind::TokenCeasedToExist(ZoneKind::Graveyard))
    );
}
