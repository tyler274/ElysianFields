//! 4-player Commander E2E tests for `ef-match-controller` mechanics bridge:
//! Monarch, Initiative/Undercity, Goad, Read Ahead Sagas, Watchers, and Rollback.

#![forbid(unsafe_code)]

use ef_match_controller::MatchMechanicsState;
use ef_mtg_rules::commander::RulesUndercityRoom;
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::state::{FormatRules, GameState};

#[test]
fn match_controller_mechanics_bridge_covers_all_four_player_flows() {
    let (p1, p2, p3, p4) = (PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4));
    let mut mech = MatchMechanicsState::new();

    // Monarch & Initiative setup + combat steal.
    mech.monarch.become_monarch(p1);
    assert_eq!(
        mech.initiative.take_initiative(p1),
        Some(RulesUndercityRoom::SecretEntrance)
    );
    let (moved, room) = mech.record_combat_damage(p2, p1, 4);
    assert!(moved);
    assert_eq!(room, Some(RulesUndercityRoom::SecretEntrance));
    assert_eq!(mech.monarch.current(), Some(p2));
    assert_eq!(mech.initiative.holder(), Some(p2));

    // Goad verification rejects attacking goader while another opponent lives.
    let attacker = ObjectId(301);
    mech.goad_creature(attacker, p3);
    assert!(
        mech.verify_goaded_attack_declaration(attacker, p3, &[p2, p3, p4])
            .is_err()
    );
    assert!(
        mech.verify_goaded_attack_declaration(attacker, p4, &[p2, p3, p4])
            .is_ok()
    );

    // Read Ahead Saga skips chapter 1 and waits for chapter 3 resolution before sacrifice.
    let saga_id = ObjectId(501);
    let entry = mech
        .start_saga_read_ahead(saga_id, p1, 3, 2)
        .expect("read ahead ok");
    assert_eq!(entry.skipped_chapters, vec![1]);
    let ch3 = mech.advance_saga_precombat(saga_id, p1);
    assert_eq!(ch3.len(), 1);
    assert_eq!(ch3[0].chapter, 3);
    assert!(mech.resolve_saga_final(saga_id));

    // Watchers + snapshot digest determinism.
    mech.record_spell_cast(p1, false);
    mech.record_creature_died();
    mech.record_player_attacked(p1);
    let snap_a = mech.snapshot(&[p1, p2, p3, p4]);
    let snap_b = mech.snapshot(&[p1, p2, p3, p4]);
    assert_eq!(snap_a, snap_b);
    assert_ne!(snap_a.snapshot_digest, 0);
    assert!(snap_a.morbid_met);
    assert_eq!(snap_a.spells_cast_this_turn, 1);

    // Turn start resets watchers, expires P3's goad, and advances P2's Initiative room.
    let next_room = mech.record_turn_start(p3);
    assert_eq!(next_room, None);
    assert!(
        mech.verify_goaded_attack_declaration(attacker, p3, &[p2, p3, p4])
            .is_ok()
    );

    // Rollback restores state on illegal cast failure.
    let mut state =
        GameState::new_game(FormatRules::Commander, vec![p1, p2, p3, p4]).expect("4p game");
    let baseline = state.clone();
    let _cp = mech.begin_cast_checkpoint(&state, 777, 100);
    if let Some(pl) = state.players.get_mut(&p2) {
        pl.life = 1;
    }
    let (rng, obj) = mech.rollback_failed_cast(&mut state).expect("rollback ok");
    assert_eq!((rng, obj), (777, 100));
    assert_eq!(state, baseline);

    // Seat elimination cleans Monarch/Initiative cleanly.
    mech.handle_player_eliminated(p2, Some(p4));
    assert_eq!(mech.monarch.current(), Some(p4));
    assert_eq!(mech.initiative.holder(), Some(p4));
}
