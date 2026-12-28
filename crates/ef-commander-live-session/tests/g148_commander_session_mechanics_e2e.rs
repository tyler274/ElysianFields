//! 4-player Commander E2E tests for live session CR mechanics wiring:
//! Monarch, Initiative/Undercity, Goad, Read Ahead Sagas, TurnWatchers, and RollbackJournal.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_commander_live_session::{CommanderMechanicsLedger, RollbackAttemptError};
use ef_mtg_rules::commander::RulesUndercityRoom;
use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId};
use ef_mtg_rules::state::{FormatRules, GameState, PermanentState, TapState};

#[test]
fn four_player_monarch_and_initiative_undercity_progression() {
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let mut ledger = CommanderMechanicsLedger::new();

    // P1 becomes Monarch and takes Initiative (enters SecretEntrance immediately).
    ledger.become_monarch(p1);
    assert!(ledger.monarch_should_draw_at_end_step(p1));
    assert!(!ledger.monarch_should_draw_at_end_step(p2));
    assert_eq!(
        ledger.take_initiative(p1),
        Some(RulesUndercityRoom::SecretEntrance)
    );

    // Zero combat damage must NOT transfer Monarch or Initiative.
    let zero_hit = ledger.on_combat_damage_to_player(p2, p1, 0);
    assert!(!zero_hit.monarch_transferred);
    assert_eq!(zero_hit.current_monarch, Some(p1));
    assert_eq!(zero_hit.initiative_room_entered, None);
    assert_eq!(zero_hit.current_initiative_holder, Some(p1));

    // P2 deals 3 combat damage to P1: steals Monarch and Initiative (P2 enters SecretEntrance).
    let hit = ledger.on_combat_damage_to_player(p2, p1, 3);
    assert!(hit.monarch_transferred);
    assert_eq!(hit.current_monarch, Some(p2));
    assert_eq!(
        hit.initiative_room_entered,
        Some(RulesUndercityRoom::SecretEntrance)
    );
    assert_eq!(ledger.watchers.damage_dealt_to(p1), 3);
    assert_eq!(ledger.watchers.life_lost_by(p1), 3);

    // P2 advances through Undercity on upkeep until completing Throne of the Dead Three.
    let t1 = ledger.on_new_turn(p2);
    assert!(t1.is_monarch);
    assert_eq!(t1.upkeep_room_entered, Some(RulesUndercityRoom::Forge));
    assert_eq!(
        ledger.on_new_turn(p2).upkeep_room_entered,
        Some(RulesUndercityRoom::Arena)
    );
    assert_eq!(
        ledger.on_new_turn(p2).upkeep_room_entered,
        Some(RulesUndercityRoom::Archives)
    );
    assert_eq!(
        ledger.on_new_turn(p2).upkeep_room_entered,
        Some(RulesUndercityRoom::ThroneOfTheDeadThree)
    );
    assert_eq!(ledger.on_new_turn(p2).upkeep_room_entered, None);
    assert_eq!(ledger.initiative.completed_runs(p2), 1);

    // CR 724.4 cleanup when P2 leaves the 4-player pod: hands Monarch/Initiative to P3.
    ledger.on_player_left_game(p2, Some(p3));
    assert_eq!(ledger.monarch.current(), Some(p3));
    assert_eq!(ledger.initiative.holder(), Some(p3));
    assert!(ledger.monarch_should_draw_at_end_step(p3));
    assert!(!ledger.monarch_should_draw_at_end_step(p4));
}

#[test]
fn four_player_goad_forcing_and_turn_start_expiration() {
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let creature = ObjectId(401);
    let mut ledger = CommanderMechanicsLedger::new();

    ledger.goad_creature(creature, p2);
    assert!(ledger.must_attack_this_combat(creature));

    // P1's alive opponents are P2, P3, P4; goaded by P2 => must attack P3 or P4.
    let legal = ledger.legal_attack_targets_for(creature, &[p2, p3, p4]);
    assert_eq!(legal, vec![p3, p4]);
    assert!(
        ledger
            .validate_goaded_attack_target(creature, p2, &[p2, p3, p4])
            .is_err()
    );
    assert!(
        ledger
            .validate_goaded_attack_target(creature, p3, &[p2, p3, p4])
            .is_ok()
    );

    // If only P2 remains alive, goaded creature may attack P2 (if able).
    assert_eq!(ledger.legal_attack_targets_for(creature, &[p2]), vec![p2]);
    assert!(
        ledger
            .validate_goaded_attack_target(creature, p2, &[p2])
            .is_ok()
    );

    // Goad expires at the start of P2's next turn.
    let _ = ledger.on_new_turn(p2);
    assert!(!ledger.must_attack_this_combat(creature));
    assert_eq!(
        ledger.legal_attack_targets_for(creature, &[p2, p3, p4]),
        vec![p2, p3, p4]
    );
    let _ = p1;
}

#[test]
fn read_ahead_saga_watchers_and_rollback_on_illegal_cast() {
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let mut ledger = CommanderMechanicsLedger::new();
    let saga_id = ObjectId(700);
    let mut controllers = BTreeMap::new();
    let _ = controllers.insert(saga_id, p1);

    // Read Ahead straight to chapter 2 of a 3-chapter Saga (chapter 1 skipped).
    let entry = ledger
        .register_saga_read_ahead(saga_id, p1, 3, [(1, "Scry"), (2, "Draw"), (3, "Finish")], 2)
        .expect("read ahead ok");
    assert_eq!(entry.skipped_chapters, vec![1]);
    assert_eq!(entry.triggered.chapter, 2);
    assert!(ledger.check_finished_sagas(&controllers).is_empty());

    // Precombat main advances to chapter 3, holding sacrifice until resolved.
    let ch3 = ledger.advance_sagas_precombat_main(p1, &controllers);
    assert_eq!(ch3.len(), 1);
    assert_eq!(ch3[0].chapter, 3);
    assert!(ledger.check_finished_sagas(&controllers).is_empty());
    assert!(ledger.resolve_saga_final_chapter(saga_id));
    assert_eq!(ledger.check_finished_sagas(&controllers).len(), 1);

    // Turn watchers track Morbid, Raid, and Storm count, then reset cleanly on new turn.
    ledger.record_spell_cast(p1, false);
    ledger.record_spell_cast(p1, true);
    ledger.record_creature_died();
    ledger.record_player_attacked(p1);
    assert!(ledger.watchers.morbid_met());
    assert!(ledger.watchers.raid_met(p1));
    assert_eq!(ledger.watchers.storm_copies_for_cast(), 1);
    let _ = ledger.on_new_turn(p2);
    assert!(!ledger.watchers.morbid_met());
    assert!(!ledger.watchers.raid_met(p1));
    assert_eq!(ledger.watchers.spells_cast_total_this_turn, 0);

    // CR 728 rollback restores exact game state, RNG cursor, and object ID cursor.
    let mut state =
        GameState::new_game(FormatRules::Commander, vec![p1, p2, p3, p4]).expect("4p game");
    let before = state.clone();
    let res: Result<(), RollbackAttemptError<&str>> =
        ledger.execute_with_rollback(&mut state, 0x1234_5678, 99, |gs| {
            // Mutate life and insert a tentative permanent before failing legality.
            if let Some(pl) = gs.players.get_mut(&p1) {
                pl.life = 31;
            }
            let _ = gs.permanents.insert(
                ObjectId(99),
                PermanentState {
                    object_id: ObjectId(99),
                    card_def_id: CardDefId("illegal_spell".to_owned()),
                    controller: p1,
                    owner: p1,
                    tapped_state: TapState::Untapped,
                    counters: BTreeMap::new(),
                    power: 2,
                    toughness: 2,
                    marked_damage: 0,
                    is_creature: true,
                },
            );
            Err("insufficient mana")
        });

    assert_eq!(
        res,
        Err(RollbackAttemptError::RolledBack {
            source: "insufficient mana",
            rng_state: 0x1234_5678,
            next_object_id: 99,
        })
    );
    assert_eq!(state, before);
    assert!(!state.permanents.contains_key(&ObjectId(99)));
    assert_ne!(ledger.digest_u64(), 0);
}
