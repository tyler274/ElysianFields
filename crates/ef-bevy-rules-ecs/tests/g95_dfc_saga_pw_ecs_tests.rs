#![forbid(unsafe_code)]
//! Deterministic Bevy `0.20.1` ECS integration tests for CR 306 Planeswalkers, CR 714 Sagas,
//! and CR 712 Transforming DFCs.

use bevy::prelude::*;
use ef_bevy_rules_ecs::{
    ActionAuditLog, ActionQueue, AttachedTo, Counters, DfcComponent, EffectiveCharacteristics,
    InZone, ObjectIdentity, PlaneswalkerComponent, PrintedCharacteristics, RulesAction,
    RulesEventLog, SagaComponent, SbaKind, StackEntryData, Tapped, TurnOrderResource, TurnStep,
    build_headless_rules_app, find_zone_entity, run_rules_cycle, spawn_card_in_zone, spawn_dfc,
    spawn_match_pod, spawn_planeswalker, spawn_saga,
};
use ef_layer_dependency_solver::CounterKind as SolverCounterKind;
use ef_mtg_rules::{
    CardDefId, DfcFace, DfcFaceSpec, DfcState, FormatRules, ObjectId, PlayerId, SagaState, ZoneKind,
};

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
fn ecs_cr_712_firefly_to_sam_transform_keeps_identity_counters_attachments_and_tapped() {
    let mut app = build_headless_rules_app(false);
    let _ = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();

    let firefly_face = DfcFaceSpec::creature(
        "Firefly, Dreamer of Glamoth",
        CardDefId::new("hsr_firefly_front"),
        3,
        2,
        3,
    )
    .legendary()
    .with_subtype("Human")
    .with_subtype("Pilot");

    let sam_face = DfcFaceSpec::creature(
        "SAM, Molten Knight",
        CardDefId::new("hsr_sam_back"),
        0,
        6,
        5,
    )
    .legendary()
    .with_card_type("Artifact")
    .with_subtype("Construct")
    .with_ability("flying")
    .with_ability("haste");

    let firefly_ent = spawn_dfc(
        app.world_mut(),
        o(501),
        DfcState::new(firefly_face, sam_face),
        p(1),
        ZoneKind::Battlefield,
        0,
    )
    .unwrap();

    // Spawn an Equipment attached to Firefly.
    let armor_ent = spawn_card_in_zone(
        app.world_mut(),
        o(502),
        PrintedCharacteristics::artifact("Glamoth Frame", 2).with_subtype("Equipment"),
        p(1),
        ZoneKind::Battlefield,
        1,
    )
    .unwrap();
    push_and_run(
        &mut app,
        RulesAction::Attach {
            attachment: o(502),
            target: o(501),
        },
    );

    // Add +1/+1 counters and tap Firefly.
    push_and_run(
        &mut app,
        RulesAction::AddCounters {
            target: o(501),
            kind: SolverCounterKind::PlusOnePlusOne,
            amount: 2,
        },
    );
    let _ = app.world_mut().entity_mut(firefly_ent).insert(Tapped);
    let identity_before = *app.world().get::<ObjectIdentity>(firefly_ent).unwrap();

    // Transform Firefly -> SAM.
    push_and_run(
        &mut app,
        RulesAction::TransformPermanent { object_id: o(501) },
    );

    // Exact CR 400.7 ObjectIdentity preserved, tapped state preserved, attachment preserved, counters preserved.
    let identity_after = *app.world().get::<ObjectIdentity>(firefly_ent).unwrap();
    assert_eq!(identity_after, identity_before);
    assert!(app.world().get::<Tapped>(firefly_ent).is_some());
    assert_eq!(
        app.world().get::<AttachedTo>(armor_ent).unwrap().0,
        firefly_ent
    );
    assert_eq!(
        app.world()
            .get::<Counters>(firefly_ent)
            .unwrap()
            .get(&SolverCounterKind::PlusOnePlusOne),
        2
    );
    assert_eq!(
        app.world()
            .get::<DfcComponent>(firefly_ent)
            .unwrap()
            .0
            .current_face,
        DfcFace::Back
    );

    let eff = app
        .world()
        .get::<EffectiveCharacteristics>(firefly_ent)
        .unwrap();
    assert_eq!(eff.name, "SAM, Molten Knight");
    assert_eq!(eff.power, 8); // 6 base + 2 (+1/+1 counters)
    assert_eq!(eff.toughness, 7); // 5 base + 2 (+1/+1 counters)
    assert!(eff.has_ability("flying"));
    assert!(eff.has_ability("haste"));
    assert_eq!(eff.mana_value, 3); // CR 712.8e: keeps front face mana value

    let transform_events = &app
        .world()
        .resource::<RulesEventLog>()
        .permanents_transformed;
    assert_eq!(transform_events.len(), 1);
    assert_eq!(transform_events[0].identity, identity_before);
    assert_eq!(transform_events[0].from_face, DfcFace::Front);
    assert_eq!(transform_events[0].to_face, DfcFace::Back);
    assert_eq!(transform_events[0].new_name, "SAM, Molten Knight");
}

#[test]
fn ecs_cr_306_kafka_loyalty_guards_combat_damage_and_cr_704_5i_sba() {
    let mut app = build_headless_rules_app(false);
    let seats = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .unwrap();
    let p1_gy = find_zone_entity(app.world_mut(), ZoneKind::Graveyard, Some(seats[&p(1)])).unwrap();

    let kafka_ent = spawn_planeswalker(
        app.world_mut(),
        o(601),
        PrintedCharacteristics::planeswalker("Kafka, Whisper of Fate", 4),
        p(1),
        ZoneKind::Battlefield,
        0,
        3,
    )
    .unwrap();

    // Non-controller rejected (CR 306.5d).
    push_and_run(
        &mut app,
        RulesAction::ActivateLoyalty {
            player: p(2),
            object_id: o(601),
            delta: 1,
        },
    );
    assert_eq!(app.world().resource::<ActionAuditLog>().rollbacks, 1);

    // Negative cost exceeding current loyalty rejected (CR 606.6).
    push_and_run(
        &mut app,
        RulesAction::ActivateLoyalty {
            player: p(1),
            object_id: o(601),
            delta: -5,
        },
    );
    assert_eq!(app.world().resource::<ActionAuditLog>().rollbacks, 2);

    // Legal +1 activation: 3 -> 4.
    push_and_run(
        &mut app,
        RulesAction::ActivateLoyalty {
            player: p(1),
            object_id: o(601),
            delta: 1,
        },
    );
    assert_eq!(
        app.world()
            .get::<PlaneswalkerComponent>(kafka_ent)
            .unwrap()
            .0
            .loyalty_counters,
        4
    );
    assert_eq!(
        app.world()
            .get::<Counters>(kafka_ent)
            .unwrap()
            .named
            .get("loyalty")
            .copied(),
        Some(4)
    );

    // Second activation in the same turn rejected (CR 606.3).
    push_and_run(
        &mut app,
        RulesAction::ActivateLoyalty {
            player: p(1),
            object_id: o(601),
            delta: -1,
        },
    );
    assert_eq!(app.world().resource::<ActionAuditLog>().rollbacks, 3);

    // Advance out of PrecombatMain to DeclareAttackers -> sorcery speed guard rejects on a new reset.
    app.world_mut()
        .get_mut::<PlaneswalkerComponent>(kafka_ent)
        .unwrap()
        .0
        .reset_turn_activation();
    app.world_mut()
        .resource_mut::<TurnOrderResource>()
        .current_step = TurnStep::DeclareAttackers;
    push_and_run(
        &mut app,
        RulesAction::ActivateLoyalty {
            player: p(1),
            object_id: o(601),
            delta: 1,
        },
    );
    assert_eq!(app.world().resource::<ActionAuditLog>().rollbacks, 4);

    // Return to PrecombatMain and test legal -1: 4 -> 3.
    app.world_mut()
        .resource_mut::<TurnOrderResource>()
        .current_step = TurnStep::PrecombatMain;
    push_and_run(
        &mut app,
        RulesAction::ActivateLoyalty {
            player: p(1),
            object_id: o(601),
            delta: -1,
        },
    );
    assert_eq!(
        app.world()
            .get::<PlaneswalkerComponent>(kafka_ent)
            .unwrap()
            .0
            .loyalty_counters,
        3
    );

    // Deal 3 combat damage to Kafka -> drops loyalty to 0 -> CR 704.5i puts Kafka into P1's graveyard!
    push_and_run(
        &mut app,
        RulesAction::DealDamage {
            source: None,
            target_player: None,
            target_permanent: Some(o(601)),
            amount: 3,
            is_combat: true,
            is_commander: false,
        },
    );
    assert_eq!(app.world().get::<InZone>(kafka_ent).unwrap().0, p1_gy);
    assert_eq!(
        app.world()
            .get::<PlaneswalkerComponent>(kafka_ent)
            .unwrap()
            .0
            .loyalty_counters,
        0
    );
    assert!(
        app.world()
            .resource::<RulesEventLog>()
            .sbas_applied
            .iter()
            .any(|e| e.entity == kafka_ent && e.kind == SbaKind::PlaneswalkerZeroLoyalty)
    );
    assert_eq!(
        app.world()
            .resource::<RulesEventLog>()
            .loyalty_activations
            .len(),
        2
    );
}

#[test]
fn ecs_cr_714_amphoreus_saga_precombat_main_triggers_and_cr_704_5s_sacrifice() {
    let mut app = build_headless_rules_app(false);
    let seats = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2)],
        FormatRules::Commander,
        TurnStep::Draw,
    )
    .unwrap();
    let bf_zone = find_zone_entity(app.world_mut(), ZoneKind::Battlefield, None).unwrap();
    let stack_zone = find_zone_entity(app.world_mut(), ZoneKind::Stack, None).unwrap();
    let p1_gy = find_zone_entity(app.world_mut(), ZoneKind::Graveyard, Some(seats[&p(1)])).unwrap();

    let saga_state = SagaState::new(
        3,
        [
            (1, "I - Chronicle of Okhema"),
            (2, "II - Titan's Reckoning"),
            (3, "III - Rekindled Coreflame"),
        ],
    );
    let saga_ent = spawn_saga(
        app.world_mut(),
        o(701),
        PrintedCharacteristics::saga("Song of Amphoreus", 3),
        p(1),
        ZoneKind::Battlefield,
        0,
        saga_state,
    )
    .unwrap();

    // Advance Draw -> PrecombatMain triggers Chapter I turn-based action (CR 714.3b).
    push_and_run(&mut app, RulesAction::AdvanceStep);
    assert_eq!(
        app.world()
            .get::<SagaComponent>(saga_ent)
            .unwrap()
            .0
            .lore_counters,
        1
    );
    assert_eq!(app.world().get::<InZone>(saga_ent).unwrap().0, bf_zone);
    assert_eq!(
        app.world()
            .get::<Counters>(saga_ent)
            .unwrap()
            .named
            .get("lore")
            .copied(),
        Some(1)
    );

    // Chapter I trigger was flushed onto the stack.
    let stack_labels: Vec<String> = app
        .world_mut()
        .query::<(&InZone, &StackEntryData)>()
        .iter(app.world())
        .filter(|(iz, _)| iz.0 == stack_zone)
        .map(|(_, d)| d.label.clone())
        .collect();
    assert_eq!(stack_labels, vec!["I - Chronicle of Okhema"]);

    // Resolve Chapter I trigger.
    push_and_run(&mut app, RulesAction::ResolveTopOfStack);
    assert_eq!(app.world().get::<InZone>(saga_ent).unwrap().0, bf_zone);

    // Advance lore by 2 (reaching Chapter III) -> Chapters II and III triggered; Saga MUST stay
    // on the battlefield while Chapter III is still on the stack (CR 704.5s / CR 714.4)!
    push_and_run(
        &mut app,
        RulesAction::AdvanceSagaLore {
            object_id: o(701),
            amount: 2,
        },
    );
    assert_eq!(
        app.world()
            .get::<SagaComponent>(saga_ent)
            .unwrap()
            .0
            .lore_counters,
        3
    );
    assert_eq!(app.world().get::<InZone>(saga_ent).unwrap().0, bf_zone);

    // Resolve Chapter III (top of LIFO stack); Chapter II is still on the stack so Saga persists!
    push_and_run(&mut app, RulesAction::ResolveTopOfStack);
    assert_eq!(app.world().get::<InZone>(saga_ent).unwrap().0, bf_zone);

    // Resolve final remaining chapter trigger (Chapter II); NOW CR 704.5s sacrifices the Saga!
    push_and_run(&mut app, RulesAction::ResolveTopOfStack);
    assert_eq!(app.world().get::<InZone>(saga_ent).unwrap().0, p1_gy);
    assert!(
        app.world()
            .resource::<RulesEventLog>()
            .sbas_applied
            .iter()
            .any(|e| e.entity == saga_ent && e.kind == SbaKind::SagaFinalChapterSacrifice)
    );
    let chapters: Vec<u32> = app
        .world()
        .resource::<RulesEventLog>()
        .saga_chapters_triggered
        .iter()
        .map(|e| e.chapter)
        .collect();
    assert_eq!(chapters, vec![1, 2, 3]);
}
