#![forbid(unsafe_code)]
//! E2E tests for CR 310 Battles, CR 702.152 Blitz markers, CR 702.126 exiled-card
//! counters, CR 701.15 Blink, and `init_library` / `assert_library_order`.

use std::collections::BTreeMap;

use ef_mtg_rules::planeswalker::BattleError;
use ef_mtg_rules::zones::AttachmentKind;
use ef_mtg_rules::{
    BattleCardState, CardDefId, CounterKind, FormatRules, GameState, ObjectId, PermanentState,
    PlayerId, TapState, ZoneId,
};

fn test_permanent(id: ObjectId, owner: PlayerId, controller: PlayerId) -> PermanentState {
    PermanentState {
        object_id: id,
        card_def_id: CardDefId::new("test_card"),
        controller,
        owner,
        tapped_state: TapState::Tapped,
        counters: BTreeMap::from([(CounterKind::PlusOnePlusOne, 3)]),
        power: 2,
        toughness: 2,
        marked_damage: 1,
        is_creature: true,
    }
}

#[test]
fn cr310_battle_state_tracks_defense_protector_and_defeat_exile() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let bid = ObjectId(70);
    let mut state = GameState::new_game(FormatRules::Commander, vec![p1, p2, p3]).expect("init");

    // CR 310.11a rejects protector == controller.
    assert_eq!(
        BattleCardState::new_siege(bid, p1, p1, 5),
        Err(BattleError::ProtectorMatchesController {
            controller: p1,
            protector: p1,
        })
    );

    let battle = BattleCardState::new_siege(bid, p1, p2, 5).expect("valid siege");
    let _ = state.permanents.insert(bid, test_permanent(bid, p1, p1));
    state.register_battle(battle);

    assert_eq!(state.battle_defense(bid), Some(5));
    assert_eq!(state.battle_protector(bid), Some(p2));
    // Undefeated battle cannot be exiled for flip-cast.
    assert!(state.exile_defeated_battle(bid).is_none());

    // Partial damage leaves battle on battlefield.
    let partial = state.damage_battle(bid, 2).expect("battle present");
    assert_eq!(partial.remaining_defense, 3);
    assert!(!partial.triggered_flip_cast);
    assert_eq!(state.battle_defense(bid), Some(3));

    // Lethal damage triggers flip readiness and allows exile-for-cast.
    let lethal = state.damage_battle(bid, 10).expect("battle present");
    assert_eq!(lethal.remaining_defense, 0);
    assert!(lethal.triggered_flip_cast);

    let exiled = state.exile_defeated_battle(bid).expect("exile defeated");
    assert!(exiled.back_face_ready_to_cast());
    assert_eq!(state.battle_defense(bid), None);
    assert!(!state.permanents.contains_key(&bid));
}

#[test]
fn cr702_152_blitz_and_cr702_126_exiled_card_counters() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let c1 = ObjectId(10);
    let c2 = ObjectId(11);
    let ex1 = ObjectId(20);
    let mut state = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");

    assert!(!state.is_blitzed(c1));
    state.mark_blitzed(c1, p1);
    state.mark_blitzed(c2, p2);
    assert!(state.is_blitzed(c1));
    assert_eq!(state.blitzed_due_for_end_step_sacrifice(p1), vec![c1]);
    assert_eq!(state.blitzed_due_for_end_step_sacrifice(p2), vec![c2]);
    let marker = state.unmark_blitzed(c1).expect("marker removed");
    assert!(marker.draw_on_death);
    assert!(!state.is_blitzed(c1));

    // Exiled-card counters saturate safely and prune zeros.
    assert_eq!(
        state.counter_on_exiled_card_count(ex1, CounterKind::Charge),
        0
    );
    assert_eq!(
        state.add_counter_on_exiled_card(ex1, CounterKind::Charge, 4),
        4
    );
    assert_eq!(
        state.add_counter_on_exiled_card(ex1, CounterKind::Charge, u32::MAX),
        u32::MAX
    );
    assert_eq!(
        state.remove_counter_on_exiled_card(ex1, CounterKind::Charge, u32::MAX),
        0
    );
    assert!(state.exiled_counters.is_empty());
}

#[test]
fn cr701_15_blink_resets_object_identity_counters_attachments_and_blitz() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let old_id = ObjectId(50);
    let new_id = ObjectId(51);
    let equip_id = ObjectId(60);
    let mut state = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");

    // Owned by p1, temporarily controlled by p2, tapped, attacking, Blitzed, with counters & equipment.
    let _ = state
        .permanents
        .insert(old_id, test_permanent(old_id, p1, p2));
    let _ = state
        .permanents
        .insert(equip_id, test_permanent(equip_id, p1, p1));
    state
        .attachments
        .attach(equip_id, old_id, AttachmentKind::Equipment)
        .expect("attach equipment");
    state.mark_attacking(old_id);
    state.mark_blitzed(old_id, p2);

    // Same-ID blink and occupied target ID fail closed.
    assert!(state.blink_permanent(old_id, old_id).is_none());
    assert!(state.blink_permanent(old_id, equip_id).is_none());

    let outcome = state
        .blink_permanent(old_id, new_id)
        .expect("blink succeeds");
    assert_eq!(outcome.old_id, old_id);
    assert_eq!(outcome.new_id, new_id);
    assert_eq!(outcome.owner, p1);
    assert_eq!(
        outcome.previous_counters.get(&CounterKind::PlusOnePlusOne),
        Some(&3)
    );
    assert_eq!(outcome.detached_attachments, vec![equip_id]);
    assert!(outcome.previous_blitzed);

    assert!(!state.permanents.contains_key(&old_id));
    assert!(!state.is_attacking(old_id));
    assert!(!state.is_blitzed(old_id));
    assert_eq!(state.attachments.host_of(equip_id), None);

    let fresh = &state.permanents[&new_id];
    assert_eq!(fresh.controller, p1); // returns under owner's control
    assert_eq!(fresh.tapped_state, TapState::Untapped);
    assert_eq!(fresh.marked_damage, 0);
    assert!(fresh.counters.is_empty());
}

#[test]
fn library_init_order_assertions_and_json_roundtrip_hold() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let lib_zone = ZoneId(900);
    let mut state = GameState::new_game(FormatRules::Commander, vec![p1, p2]).expect("init");

    let expected = vec![ObjectId(1), ObjectId(2), ObjectId(3)];
    state.init_library(p1, lib_zone, expected.clone());
    assert!(state.assert_library_order(lib_zone, &expected).is_ok());

    // Wrong order produces descriptive mismatch diagnostic.
    let err = state
        .assert_library_order(lib_zone, &[ObjectId(3), ObjectId(2), ObjectId(1)])
        .expect_err("reversed order must fail");
    assert!(err.contains("library order mismatch"));

    // Missing zone fails closed.
    assert!(
        state
            .assert_library_order(ZoneId(999), &expected)
            .expect_err("missing zone must fail")
            .contains("not found")
    );

    // Populate new fields and verify full JSON snapshot round-trip.
    let battle = BattleCardState::new_siege(ObjectId(80), p1, p2, 4).expect("siege");
    state.register_battle(battle);
    state.mark_blitzed(ObjectId(81), p1);
    let _ = state.add_counter_on_exiled_card(ObjectId(82), CounterKind::Stun, 2);

    let json = serde_json::to_string(&state).expect("serialize");
    let decoded: GameState = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded.battle_defense(ObjectId(80)), Some(4));
    assert!(decoded.is_blitzed(ObjectId(81)));
    assert_eq!(
        decoded.counter_on_exiled_card_count(ObjectId(82), CounterKind::Stun),
        2
    );
    assert!(decoded.assert_library_order(lib_zone, &expected).is_ok());
}
