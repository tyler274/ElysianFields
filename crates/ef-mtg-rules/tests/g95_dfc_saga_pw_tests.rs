//! Deterministic CR 306 (Planeswalkers), CR 714 (Sagas), and CR 712 (Transforming DFCs) tests.

use std::collections::BTreeMap;

use ef_mtg_rules::{
    CardDefId, CombatStep, CounterKind, DfcFace, DfcFaceSpec, DfcState, FormatRules, GameState,
    LoyaltyActivationContext, LoyaltyActivationError, ObjectId, PermanentState, Phase,
    PlaneswalkerState, PlayerId, RULE_PLANESWALKER_ZERO_LOYALTY, RULE_SAGA_SACRIFICE, SagaState,
    TapState, ZoneContents, ZoneId, ZoneKind, apply_planeswalker_zero_loyalty_sbas,
    apply_saga_sacrifice_sbas, check_planeswalker_zero_loyalty_sbas, check_saga_sacrifice_sbas,
    transform_permanent,
};

fn setup_two_player_state() -> GameState {
    let mut state = GameState::new_game(FormatRules::Commander, vec![PlayerId(1), PlayerId(2)])
        .expect("valid game");
    let _ = state.zones.insert(
        ZoneId(1),
        ZoneContents::new(ZoneId(1), ZoneKind::Battlefield, None),
    );
    let _ = state.zones.insert(
        ZoneId(11),
        ZoneContents::new(ZoneId(11), ZoneKind::Graveyard, Some(PlayerId(1))),
    );
    let _ = state.zones.insert(
        ZoneId(12),
        ZoneContents::new(ZoneId(12), ZoneKind::Graveyard, Some(PlayerId(2))),
    );
    state
}

#[test]
fn cr_712_firefly_to_sam_transform_preserves_identity_counters_attachments_and_tapped_state() {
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

    let mut dfc = DfcState::new(firefly_face, sam_face);
    assert_eq!(dfc.current_face, DfcFace::Front);
    assert_eq!(dfc.effective_mana_value(), 3);

    let mut counters = BTreeMap::new();
    let _ = counters.insert(CounterKind::PlusOnePlusOne, 2);
    let _ = counters.insert(CounterKind::Charge, 1);

    let mut perm = PermanentState {
        object_id: ObjectId(401),
        card_def_id: CardDefId::new("hsr_firefly_front"),
        controller: PlayerId(1),
        owner: PlayerId(1),
        tapped_state: TapState::Tapped,
        counters,
        power: 2,
        toughness: 3,
        marked_damage: 1,
        is_creature: true,
    };
    let attachments = vec![ObjectId(777), ObjectId(778)];

    let outcome = transform_permanent(&mut perm, &mut dfc, &attachments);
    assert_eq!(outcome.object_id, ObjectId(401));
    assert_eq!(outcome.from_face, DfcFace::Front);
    assert_eq!(outcome.to_face, DfcFace::Back);
    assert_eq!(outcome.preserved_tapped_state, TapState::Tapped);
    assert_eq!(outcome.preserved_attachments, attachments);
    assert_eq!(
        outcome.preserved_counters.get(&CounterKind::PlusOnePlusOne),
        Some(&2)
    );
    assert_eq!(
        outcome.preserved_counters.get(&CounterKind::Charge),
        Some(&1)
    );

    // Permanent retains exact identity, controller, owner, tapped state, counters, and marked damage.
    assert_eq!(perm.object_id, ObjectId(401));
    assert_eq!(perm.controller, PlayerId(1));
    assert_eq!(perm.owner, PlayerId(1));
    assert_eq!(perm.tapped_state, TapState::Tapped);
    assert_eq!(perm.marked_damage, 1);
    assert_eq!(perm.card_def_id, CardDefId::new("hsr_sam_back"));
    assert_eq!(perm.power, 6);
    assert_eq!(perm.toughness, 5);
    assert_eq!(perm.effective_power(), 8);
    assert_eq!(perm.effective_toughness(), 7);
    assert_eq!(dfc.current_face, DfcFace::Back);
    assert_eq!(dfc.transform_count, 1);
    // CR 712.8e: back face retains front face's mana value.
    assert_eq!(dfc.effective_mana_value(), 3);

    // Transform back to Firefly preserves state identically.
    let back_outcome = transform_permanent(&mut perm, &mut dfc, &attachments);
    assert_eq!(back_outcome.from_face, DfcFace::Back);
    assert_eq!(back_outcome.to_face, DfcFace::Front);
    assert_eq!(perm.object_id, ObjectId(401));
    assert_eq!(perm.card_def_id, CardDefId::new("hsr_firefly_front"));
    assert_eq!(perm.effective_power(), 4);
    assert_eq!(perm.effective_toughness(), 5);
    assert_eq!(dfc.transform_count, 2);
}

#[test]
fn cr_306_kafka_planeswalker_loyalty_guards_damage_and_cr_704_5i_sba() {
    let mut state = setup_two_player_state();
    let kafka_id = ObjectId(306);
    let _ = state.permanents.insert(
        kafka_id,
        PermanentState {
            object_id: kafka_id,
            card_def_id: CardDefId::new("hsr_kafka_pw"),
            controller: PlayerId(1),
            owner: PlayerId(1),
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 0,
            toughness: 0,
            marked_damage: 0,
            is_creature: false,
        },
    );
    state
        .zones
        .get_mut(&ZoneId(1))
        .expect("bf")
        .push_top(kafka_id);

    let mut kafka = PlaneswalkerState::new(3);
    assert_eq!(kafka.starting_loyalty, 3);
    assert_eq!(kafka.loyalty_counters, 3);
    assert!(!kafka.loyalty_activated_this_turn);

    let ctx = |actor: PlayerId, active_player: PlayerId, phase: Phase, stack_empty: bool| {
        LoyaltyActivationContext {
            object_id: kafka_id,
            controller: PlayerId(1),
            actor,
            active_player,
            phase,
            stack_empty,
        }
    };

    // Non-controller cannot activate.
    assert_eq!(
        kafka.activate_loyalty(ctx(PlayerId(2), PlayerId(1), Phase::PrecombatMain, true), 1),
        Err(LoyaltyActivationError::NotController {
            object_id: kafka_id,
            expected: PlayerId(1),
            actual: PlayerId(2),
        })
    );

    // Non-sorcery timing rejected: combat phase, non-empty stack, opponent's turn.
    assert!(matches!(
        kafka.activate_loyalty(
            ctx(
                PlayerId(1),
                PlayerId(1),
                Phase::Combat(CombatStep::DeclareAttackers),
                true,
            ),
            1,
        ),
        Err(LoyaltyActivationError::NotSorcerySpeed { .. })
    ));
    assert!(matches!(
        kafka.activate_loyalty(
            ctx(PlayerId(1), PlayerId(1), Phase::PrecombatMain, false),
            1,
        ),
        Err(LoyaltyActivationError::NotSorcerySpeed { .. })
    ));
    assert!(matches!(
        kafka.activate_loyalty(ctx(PlayerId(1), PlayerId(2), Phase::PrecombatMain, true), 1),
        Err(LoyaltyActivationError::NotSorcerySpeed { .. })
    ));

    // Insufficient loyalty for -4 ultimate rejected without flipping once-per-turn flag.
    assert_eq!(
        kafka.activate_loyalty(
            ctx(PlayerId(1), PlayerId(1), Phase::PrecombatMain, true),
            -4,
        ),
        Err(LoyaltyActivationError::InsufficientLoyalty {
            object_id: kafka_id,
            required: 4,
            available: 3,
        })
    );
    assert!(!kafka.loyalty_activated_this_turn);

    // Legal +1 activation in PrecombatMain: 3 -> 4.
    let plus_out = kafka
        .activate_loyalty(ctx(PlayerId(1), PlayerId(1), Phase::PrecombatMain, true), 1)
        .expect("legal +1");
    assert_eq!(plus_out.previous_loyalty, 3);
    assert_eq!(plus_out.new_loyalty, 4);
    assert!(kafka.loyalty_activated_this_turn);

    // Second activation in same turn rejected (CR 606.3).
    assert_eq!(
        kafka.activate_loyalty(
            ctx(PlayerId(1), PlayerId(1), Phase::PostcombatMain, true),
            -1,
        ),
        Err(LoyaltyActivationError::AlreadyActivatedThisTurn {
            object_id: kafka_id,
        })
    );

    // Next turn resets activation flag; legal -2 activation: 4 -> 2.
    kafka.reset_turn_activation();
    let minus_out = kafka
        .activate_loyalty(
            ctx(PlayerId(1), PlayerId(1), Phase::PostcombatMain, true),
            -2,
        )
        .expect("legal -2");
    assert_eq!(minus_out.previous_loyalty, 4);
    assert_eq!(minus_out.new_loyalty, 2);

    // 1 combat damage leaves Kafka at 1 loyalty -> no CR 704.5i SBA yet.
    assert_eq!(kafka.apply_damage(1), 1);
    assert!(check_planeswalker_zero_loyalty_sbas([(kafka_id, PlayerId(1), &kafka)]).is_empty());

    // 3 more combat damage drops Kafka to 0 loyalty (saturating) -> CR 704.5i moves to owner GY.
    assert_eq!(kafka.apply_damage(3), 0);
    let sbas = check_planeswalker_zero_loyalty_sbas([(kafka_id, PlayerId(1), &kafka)]);
    assert_eq!(sbas.len(), 1);
    assert_eq!(sbas[0].object_id, kafka_id);
    assert_eq!(sbas[0].rule, RULE_PLANESWALKER_ZERO_LOYALTY);

    let moved = apply_planeswalker_zero_loyalty_sbas(&mut state, &sbas);
    assert_eq!(moved, vec![kafka_id]);
    assert!(!state.permanents.contains_key(&kafka_id));
    assert!(!state.zones[&ZoneId(1)].contains(kafka_id));
    assert!(state.zones[&ZoneId(11)].contains(kafka_id));
}

#[test]
fn cr_714_three_chapter_penacony_saga_progression_and_cr_704_5s_sacrifice() {
    let mut state = setup_two_player_state();
    let saga_id = ObjectId(714);
    let _ = state.permanents.insert(
        saga_id,
        PermanentState {
            object_id: saga_id,
            card_def_id: CardDefId::new("hsr_fall_of_penacony"),
            controller: PlayerId(1),
            owner: PlayerId(1),
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 0,
            toughness: 0,
            marked_damage: 0,
            is_creature: false,
        },
    );
    state
        .zones
        .get_mut(&ZoneId(1))
        .expect("bf")
        .push_top(saga_id);

    let mut saga = SagaState::new(
        3,
        [
            (1, "I - Dreamscape Arrival"),
            (2, "II - Harmonic Fracture"),
            (3, "III - Dawn of Order"),
        ],
    );

    // Chapter I on ETB (CR 714.3a).
    let ch1 = saga.advance_on_etb(saga_id, PlayerId(1));
    assert_eq!(ch1.len(), 1);
    assert_eq!(ch1[0].chapter, 1);
    assert_eq!(ch1[0].label, "I - Dreamscape Arrival");
    assert_eq!(saga.lore_counters, 1);
    assert!(!saga.should_sacrifice_sba());

    // Non-precombat-main phases do NOT advance lore counters (CR 714.3b).
    assert!(
        saga.advance_on_precombat_main(saga_id, PlayerId(1), Phase::PostcombatMain)
            .is_empty()
    );
    assert!(
        saga.advance_on_precombat_main(
            saga_id,
            PlayerId(1),
            Phase::Combat(CombatStep::BeginningOfCombat),
        )
        .is_empty()
    );
    assert_eq!(saga.lore_counters, 1);

    // Turn 2 PrecombatMain -> Chapter II.
    let ch2 = saga.advance_on_precombat_main(saga_id, PlayerId(1), Phase::PrecombatMain);
    assert_eq!(ch2.len(), 1);
    assert_eq!(ch2[0].chapter, 2);
    assert_eq!(ch2[0].label, "II - Harmonic Fracture");
    assert_eq!(saga.lore_counters, 2);
    assert!(!saga.should_sacrifice_sba());

    // Turn 3 PrecombatMain -> Chapter III; final chapter is on the stack so NOT sacrificed yet!
    let ch3 = saga.advance_on_precombat_main(saga_id, PlayerId(1), Phase::PrecombatMain);
    assert_eq!(ch3.len(), 1);
    assert_eq!(ch3[0].chapter, 3);
    assert_eq!(ch3[0].label, "III - Dawn of Order");
    assert_eq!(saga.lore_counters, 3);
    assert!(saga.final_chapter_on_stack);
    assert!(check_saga_sacrifice_sbas([(saga_id, PlayerId(1), &saga)]).is_empty());

    // All three chapter triggers were queued in deterministic ascending order.
    let drained = saga.drain_triggered_chapters();
    assert_eq!(
        drained.iter().map(|t| t.chapter).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );

    // Once the final chapter leaves the stack, CR 704.5s / CR 714.4 sacrifices the Saga.
    saga.mark_final_chapter_resolved();
    let sbas = check_saga_sacrifice_sbas([(saga_id, PlayerId(1), &saga)]);
    assert_eq!(sbas.len(), 1);
    assert_eq!(sbas[0].object_id, saga_id);
    assert_eq!(sbas[0].chapter_count, 3);
    assert_eq!(sbas[0].lore_counters, 3);
    assert_eq!(sbas[0].rule, RULE_SAGA_SACRIFICE);

    let sacrificed = apply_saga_sacrifice_sbas(&mut state, &sbas);
    assert_eq!(sacrificed, vec![saga_id]);
    assert!(!state.permanents.contains_key(&saga_id));
    assert!(!state.zones[&ZoneId(1)].contains(saga_id));
    assert!(state.zones[&ZoneId(11)].contains(saga_id));
}
