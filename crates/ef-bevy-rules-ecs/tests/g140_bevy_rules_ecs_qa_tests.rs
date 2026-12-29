//! Integration QA for `ef-bevy-rules-ecs`: rules enforcement, CR 704.5 SBA fixed point,
//! CR 613 layer ordering bounds, trigger admission conservation, and 4-seat priority/APNAP.

#![forbid(unsafe_code)]

use bevy::prelude::*;
use ef_bevy_rules_ecs::{
    Eliminated, InZone, LifeTotal, PrintedCharacteristics, RULES_ECS_BOUNDS_KANI_HARNESS_COUNT,
    RulesEventLog, SbaKind, TurnOrderResource, TurnStep, admit_triggers_bounded_pure,
    apnap_rank_for_player, build_headless_rules_app, clamp_sba_iteration_cap_pure,
    clamp_trigger_queue_cap_pure, cr613_layer_sort_key_pure, find_zone_entity, run_rules_cycle,
    spawn_card_in_zone, spawn_match_pod, spawn_token_in_zone, step_sba_iteration_pure,
};
use ef_mtg_rules::{FormatRules, LossReason, ObjectId, PlayerId, ZoneKind};

fn p(n: u32) -> PlayerId {
    PlayerId(n)
}

fn o(n: u64) -> ObjectId {
    ObjectId(n)
}

#[test]
fn sba_fixed_point_eliminates_zero_life_and_cleans_non_battlefield_tokens() {
    let mut app = build_headless_rules_app(false);
    let seats = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2), p(3), p(4)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .expect("spawn 4-seat Commander pod");

    // Set seat 2 life to 0 -> CR 704.5a elimination on next SBA cycle.
    app.world_mut()
        .entity_mut(seats[&p(2)])
        .insert(LifeTotal(0));

    let bf_token = spawn_token_in_zone(
        app.world_mut(),
        o(101),
        PrintedCharacteristics::creature("Battlefield Soldier", 0, 1, 1),
        p(1),
        ZoneKind::Battlefield,
        0,
    )
    .expect("battlefield token");
    let gy_token = spawn_token_in_zone(
        app.world_mut(),
        o(102),
        PrintedCharacteristics::creature("Graveyard Spirit", 0, 1, 1),
        p(1),
        ZoneKind::Graveyard,
        0,
    )
    .expect("graveyard token");
    let real_gy_card = spawn_card_in_zone(
        app.world_mut(),
        o(103),
        PrintedCharacteristics::creature("Real Card", 2, 2, 2),
        p(1),
        ZoneKind::Graveyard,
        1,
    )
    .expect("real graveyard card");

    run_rules_cycle(&mut app);

    let elim = app
        .world()
        .get::<Eliminated>(seats[&p(2)])
        .expect("seat 2 must be eliminated at 0 life");
    assert_eq!(elim.reason, LossReason::ZeroOrLessLife);
    assert!(app.world().get::<Eliminated>(seats[&p(1)]).is_none());

    let bf_zone = find_zone_entity(app.world_mut(), ZoneKind::Battlefield, None).expect("bf zone");
    let p1_gy =
        find_zone_entity(app.world_mut(), ZoneKind::Graveyard, Some(seats[&p(1)])).expect("gy");
    assert_eq!(app.world().get::<InZone>(bf_token).unwrap().0, bf_zone);
    assert!(app.world().get_entity(gy_token).is_err());
    assert_eq!(app.world().get::<InZone>(real_gy_card).unwrap().0, p1_gy);

    let log = app.world().resource::<RulesEventLog>();
    assert!(
        log.sbas_applied
            .iter()
            .any(|evt| matches!(evt.kind, SbaKind::PlayerLoses(LossReason::ZeroOrLessLife)))
    );
}

#[test]
fn cr613_layer_ordering_sba_cap_and_trigger_admission_stay_bounded() {
    assert_eq!(RULES_ECS_BOUNDS_KANI_HARNESS_COUNT, 2);

    // Layer sort keys must be strictly ascending across layers 1..=7 and sublayers 'a'..='e'.
    let mut prev_key = 0_u16;
    for layer in 1_u8..=7_u8 {
        for sub in b'a'..=b'e' {
            let key = cr613_layer_sort_key_pure(layer, sub).expect("layer key");
            assert!(
                key > prev_key,
                "layer {layer}{sub} must sort strictly after previous key"
            );
            prev_key = key;
        }
    }

    // SBA iteration cap clamping and step progression: returns (next_iter, cap_reached).
    let sba_cap = clamp_sba_iteration_cap_pure(u32::MAX);
    assert!(sba_cap >= 1);
    assert_eq!(step_sba_iteration_pure(0, 2), (1, false));
    assert_eq!(step_sba_iteration_pure(1, 2), (2, true));
    assert_eq!(step_sba_iteration_pure(2, 2), (2, true));

    // Trigger queue admission exact conservation: admitted + dropped == requested.
    let trig_cap = clamp_trigger_queue_cap_pure(16);
    assert_eq!(trig_cap, 16);
    let adm = admit_triggers_bounded_pure(12, 10, trig_cap);
    assert_eq!(adm.admitted + adm.dropped, 10);
    assert_eq!(adm.new_depth, 16);
    assert_eq!(adm.admitted, 4);
    assert_eq!(adm.dropped, 6);
}

#[test]
fn four_seat_apnap_order_places_active_player_first_and_wraps_cleanly() {
    let mut app = build_headless_rules_app(false);
    let _seats = spawn_match_pod(
        app.world_mut(),
        &[p(1), p(2), p(3), p(4)],
        FormatRules::Commander,
        TurnStep::PrecombatMain,
    )
    .expect("spawn 4-seat pod");

    let active = app
        .world()
        .resource::<TurnOrderResource>()
        .inner
        .active_player();
    assert_eq!(apnap_rank_for_player(app.world(), active), 0);
    let mut ranks: Vec<u8> = [p(1), p(2), p(3), p(4)]
        .into_iter()
        .map(|pid| apnap_rank_for_player(app.world(), pid))
        .collect();
    ranks.sort_unstable();
    assert_eq!(ranks, vec![0, 1, 2, 3]);
}
