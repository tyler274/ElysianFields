#![forbid(unsafe_code)]
//! 4-player live-session E2E parity tests for CR 706 die rolls, choice-amount queues,
//! mana auto-payment policy, CR 730 day/night, attacking objects, win flags, emblems,
//! and Undercity dungeon rooms.

use ef_commander_live_session::{
    CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig,
};
use ef_mtg_rules::commander::RulesUndercityRoom;
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::mana::ManaAutoPaymentPolicy;
use ef_mtg_rules::planeswalker::EmblemDescriptor;
use ef_mtg_rules::random_and_choices::DayNightState;

fn four_player_session() -> CommanderLiveSession {
    let config = SessionConfig::new(
        2026_1228,
        vec![
            SeatConfig {
                seat: PlayerId(0),
                display_name: "Seat 0".to_owned(),
                role: SeatRole::Human,
                deck: DeckId::AstralExpress,
            },
            SeatConfig {
                seat: PlayerId(1),
                display_name: "Seat 1".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::BelobogCitadel,
            },
            SeatConfig {
                seat: PlayerId(2),
                display_name: "Seat 2".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::XianzhouLuofu,
            },
            SeatConfig {
                seat: PlayerId(3),
                display_name: "Seat 3".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::PenaconyReverie,
            },
        ],
    );
    CommanderLiveSession::new(config).expect("4-player live session initializes")
}

#[test]
fn live_session_cr706_queues_mana_policy_and_queries_match_engine_state() {
    let mut session = four_player_session();
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let atk = ObjectId(901);

    assert_eq!(
        session.mana_auto_payment_policy(),
        ManaAutoPaymentPolicy::Auto
    );
    assert_eq!(session.day_night_state(), DayNightState::Neither);
    assert!(!session.is_object_attacking(atk));
    assert!(!session.has_player_won(p0));
    assert_eq!(session.player_emblem_count(p1), 0);
    assert_eq!(session.player_dungeon_room(p2), None);

    assert!(session.set_die_roll_override(99));
    assert!(session.set_die_roll_override(0));
    assert!(session.queue_choice_amount(7));
    session.disable_mana_auto_payment();
    session.set_day_night_state(DayNightState::Day);
    session.engine_mut().state.game.mark_attacking(atk);
    session.engine_mut().state.game.record_player_win(p0);
    let _ = session
        .engine_mut()
        .state
        .game
        .emblems
        .push(EmblemDescriptor::new_command_zone(
            ObjectId(702),
            p1,
            "Banner",
            "Creatures get +1/+0",
        ));
    let _ = session
        .engine_mut()
        .state
        .game
        .initiative
        .take_initiative(p2);

    let players = [p0, p1, p2, p3];
    let objects = [atk];
    let snap = session.cr706_session_snapshot(&players, &objects);
    assert_eq!(snap.mana_auto_payment, ManaAutoPaymentPolicy::Manual);
    assert_eq!(snap.die_rolls_queued, 2);
    assert_eq!(snap.choice_amounts_queued, 1);
    assert_eq!(snap.day_night, DayNightState::Day);
    assert!(snap.attacking_objects.contains(&atk));
    assert!(snap.won_players.contains(&p0));
    assert_eq!(snap.emblem_counts.get(&p1).copied(), Some(1));
    assert_eq!(
        snap.dungeon_rooms.get(&p2).copied(),
        Some(RulesUndercityRoom::SecretEntrance)
    );

    // Override clamping (99 -> 20 on d20, 0 -> false on coin flip) and choice dequeue.
    assert_eq!(session.roll_d20(), 20);
    assert!(!session.flip_coin());
    assert_eq!(session.take_choice_amount(), Some(7));
    assert_eq!(session.take_choice_amount(), None);
    let fallback_d6 = session.roll_d6();
    assert!((1..=6).contains(&fallback_d6));

    session.enable_mana_auto_payment();
    assert_eq!(
        session.mana_auto_payment_policy(),
        ManaAutoPaymentPolicy::Auto
    );
    let after = session.cr706_session_snapshot(&players, &objects);
    assert_eq!(after.die_rolls_queued, 0);
    assert_eq!(after.die_rolls_made, 3);
    assert_eq!(after.choice_amounts_queued, 0);
    assert_eq!(after.choice_amounts_consumed, 1);
}
