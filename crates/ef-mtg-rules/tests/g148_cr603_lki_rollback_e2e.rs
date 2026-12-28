#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_rules::ids::{AbilityId, CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::stack::{StackItem, StackItemKind};
use ef_mtg_rules::state::{
    CounterKind, FormatRules, GameState, LkiRegistry, MAX_LKI_ENTRIES, PermanentState,
    RollbackError, RollbackJournal, TapState,
};
use ef_mtg_rules::triggers::{
    InterveningIfCondition, InterveningIfResolution, PendingTrigger, TriggerTiming, TurnWatchers,
    filter_pending_triggers_with_intervening_if, resolve_triggered_with_intervening_if,
    should_trigger_on_event,
};
use ef_mtg_rules::zones::ZoneKind;

fn make_perm(id: u64, owner: PlayerId, power: i32, toughness: i32) -> PermanentState {
    let mut counters = BTreeMap::new();
    let _ = counters.insert(CounterKind::PlusOnePlusOne, 2);
    PermanentState {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("card-{id}")),
        controller: owner,
        owner,
        tapped_state: TapState::Tapped,
        counters,
        power,
        toughness,
        marked_damage: 1,
        is_creature: true,
    }
}

#[test]
fn cr603_watchers_and_intervening_if_check_creation_resolution_and_reset() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let mut state = GameState::new_game(FormatRules::Commander, vec![p0, p1]).expect("new game");
    let _ = state
        .permanents
        .insert(ObjectId(10), make_perm(10, p0, 2, 2));

    let mut watchers = TurnWatchers::new();
    assert!(!watchers.morbid_met());
    assert!(!watchers.raid_met(p0));
    assert_eq!(watchers.storm_copies_for_cast(), 0);

    // Before creature dies, Morbid trigger does NOT fire at creation.
    let morbid_cond = InterveningIfCondition::Morbid;
    assert!(!should_trigger_on_event(&morbid_cond, &state, &watchers));

    watchers.record_creature_died();
    watchers.record_player_attacked(p0);
    watchers.record_spell_cast(p0, false);
    watchers.record_spell_cast(p1, true);
    watchers.record_life_lost(p1, 4);
    watchers.record_damage_dealt(p1, 4);

    assert!(watchers.morbid_met());
    assert!(watchers.raid_met(p0));
    assert!(!watchers.raid_met(p1));
    assert_eq!(watchers.storm_copies_for_cast(), 1);
    assert_eq!(watchers.spells_cast_by(p0), 1);
    assert_eq!(watchers.life_lost_by(p1), 4);
    assert_eq!(watchers.damage_dealt_to(p1), 4);

    let on_bf = InterveningIfCondition::PermanentStillOnBattlefield(ObjectId(10));
    let mut cond_map = BTreeMap::new();
    let _ = cond_map.insert(AbilityId(1), morbid_cond);
    let _ = cond_map.insert(AbilityId(2), on_bf.clone());
    let _ = cond_map.insert(AbilityId(3), InterveningIfCondition::Raid { player: p1 });

    let pending = vec![
        PendingTrigger {
            source: ObjectId(10),
            controller: p0,
            ability_id: AbilityId(1),
            timing: TriggerTiming::EndStepStart,
            order_hint: 0,
        },
        PendingTrigger {
            source: ObjectId(10),
            controller: p0,
            ability_id: AbilityId(2),
            timing: TriggerTiming::UpkeepStart,
            order_hint: 1,
        },
        PendingTrigger {
            source: ObjectId(10),
            controller: p1,
            ability_id: AbilityId(3),
            timing: TriggerTiming::EndStepStart,
            order_hint: 2,
        },
    ];
    let kept = filter_pending_triggers_with_intervening_if(pending, &cond_map, &state, &watchers);
    assert_eq!(kept.len(), 2);
    assert_eq!(
        resolve_triggered_with_intervening_if(&on_bf, &state, &watchers),
        InterveningIfResolution::Resolve
    );

    // Permanent leaves battlefield before resolution -> intervening-if fizzles.
    let _ = state.permanents.remove(&ObjectId(10));
    assert_eq!(
        resolve_triggered_with_intervening_if(&on_bf, &state, &watchers),
        InterveningIfResolution::FizzledOnResolution
    );

    // Turn reset clears all turn-scoped watchers cleanly.
    watchers.reset_for_new_turn();
    assert!(!watchers.morbid_met());
    assert!(!watchers.raid_met(p0));
    assert_eq!(watchers.spells_cast_total_this_turn, 0);
    assert_eq!(watchers.life_lost_by(p1), 0);
    assert_eq!(watchers.damage_dealt_to(p1), 0);
}

#[test]
fn cr608_2h_lki_preserves_pre_departure_characteristics_and_bounds_capacity() {
    let p0 = PlayerId(0);
    let mut state =
        GameState::new_game(FormatRules::Commander, vec![p0, PlayerId(1)]).expect("game");
    let perm = make_perm(42, p0, 3, 4);
    let _ = state.permanents.insert(ObjectId(42), perm);

    let mut lki = LkiRegistry::new();
    // Live lookup sees current battlefield values (3+2 = 5, 4+2 = 6).
    let live = lki.get_or_live(&state, ObjectId(42)).expect("live");
    assert_eq!(live.effective_power, 5);
    assert_eq!(live.effective_toughness, 6);
    assert_eq!(live.destination_zone, ZoneKind::Battlefield);

    let captured = lki
        .capture_from_game_state(&state, ObjectId(42), ZoneKind::Graveyard)
        .expect("captured");
    assert_eq!(captured.effective_power, 5);
    assert_eq!(captured.effective_toughness, 6);
    assert_eq!(captured.destination_zone, ZoneKind::Graveyard);

    // After object leaves battlefield, get_or_live returns exact LKI.
    let _ = state.permanents.remove(&ObjectId(42));
    let resolved = lki.get_or_live(&state, ObjectId(42)).expect("lki fallback");
    assert_eq!(resolved, captured);

    // Bounded capacity eviction prevents unbounded growth.
    for i in 100..(100 + MAX_LKI_ENTRIES as u64 + 16) {
        let _ = lki.capture_departure(&make_perm(i, p0, 1, 1), ZoneKind::Graveyard, 1);
    }
    assert!(lki.len() <= MAX_LKI_ENTRIES);
}

#[test]
fn cr728_rollback_restores_exact_state_rng_and_leaves_zero_orphaned_objects() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let mut state = GameState::new_game(FormatRules::Commander, vec![p0, p1]).expect("game");
    let _ = state.permanents.insert(ObjectId(1), make_perm(1, p0, 2, 2));

    let baseline_json = state.to_snapshot_json().expect("baseline json");
    let mut journal = RollbackJournal::new();
    let _ = journal.begin(&state, 0xABCD_1234, 500);

    // Simulate tentative mid-flight mutations for an illegal spell cast.
    let _ = state.permanents.remove(&ObjectId(1));
    state.stack.push(StackItem {
        id: ObjectId(500),
        kind: StackItemKind::TriggeredAbility {
            source: ObjectId(1),
            controller: p0,
            ability_id: AbilityId(99),
        },
    });
    if let Some(player) = state.players.get_mut(&p0) {
        player.life -= 10;
    }

    let (rng_restored, next_id_restored) = journal.rollback_last(&mut state).expect("rollback ok");
    assert_eq!(rng_restored, 0xABCD_1234);
    assert_eq!(next_id_restored, 500);
    assert!(state.stack.is_empty());
    assert!(state.permanents.contains_key(&ObjectId(1)));
    assert_eq!(
        state.to_snapshot_json().expect("restored json"),
        baseline_json
    );

    // Empty journal fails closed.
    assert_eq!(
        journal.rollback_last(&mut state),
        Err(RollbackError::EmptyJournal)
    );

    // Tampered checkpoint digest fails closed.
    let mut tampered = state.capture_rollback_checkpoint(7, 42, 600);
    tampered.rng_state = 99;
    assert!(matches!(
        state.restore_rollback_checkpoint(&tampered),
        Err(RollbackError::DigestMismatch {
            checkpoint_id: 7,
            ..
        })
    ));
}
