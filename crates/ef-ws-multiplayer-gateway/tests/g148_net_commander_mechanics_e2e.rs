//! 4-player + Spectator WebSocket gateway E2E tests verifying mechanics relay,
//! reconnect digest parity, and strict `DecklistVisibility` / hidden-zone isolation.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_commander_live_session::CommanderMechanicsLedger;
use ef_ws_multiplayer_gateway::{
    DecklistVisibility, GatewayDecklistFrame, RelayedMechanicsFrame,
    project_mechanics_for_recipient, verify_reconnect_frame_parity,
};

fn decode_json<T: serde::de::DeserializeOwned>(raw: &str) -> T {
    serde_json::from_str(raw).expect("valid json literal")
}

fn sample_pod_decklists() -> Vec<GatewayDecklistFrame> {
    (0u8..4)
        .map(|seat| GatewayDecklistFrame {
            owner_seat: seat,
            deck_card_count: 100,
            commanders: vec![format!("Commander Seat {seat}")],
            decklist_cards: vec![format!("Secret Decklist Card {seat}")],
            hand_cards: vec![format!("Secret Hand Card {seat}")],
            library_order: vec![format!("Secret Top Library Card {seat}")],
        })
        .collect()
}

#[test]
fn gateway_relays_mechanics_with_reconnect_parity_and_privacy_isolation() {
    // Drive authoritative 4-player mechanics via ef-commander-live-session ledger.
    let mut ledger = CommanderMechanicsLedger::new();
    let (p1, p2, p3) = (decode_json("1"), decode_json("2"), decode_json("3"));
    ledger.become_monarch(p1);
    let _ = ledger.take_initiative(p1);
    let _ = ledger.on_combat_damage_to_player(p2, p1, 3);
    ledger.goad_creature(decode_json("55"), p3);
    let _ = ledger
        .register_saga_read_ahead(
            decode_json("88"),
            p1,
            3,
            [(1, "I"), (2, "II"), (3, "III")],
            2,
        )
        .expect("read ahead ok");
    ledger.record_spell_cast(p2, false);
    ledger.record_creature_died();

    let mut initiative_rooms = BTreeMap::new();
    if let Some(room) = ledger.initiative.current_room(p2) {
        let room_label = serde_json::to_value(room)
            .expect("room json")
            .as_str()
            .expect("room string")
            .to_owned();
        assert_eq!(room_label, "secret_entrance");
        let _ = initiative_rooms.insert(1, room_label);
    }

    let mut frame = RelayedMechanicsFrame {
        seq: 42,
        turn_number: 5,
        monarch_seat: Some(1),
        initiative_seat: Some(1),
        initiative_rooms,
        goaded_creatures_count: 1,
        active_sagas_count: ledger.sagas.len(),
        spells_cast_this_turn: ledger.watchers.spells_cast_total_this_turn,
        morbid_met: ledger.watchers.morbid_met(),
        rollback_depth: ledger.rollback_journal.depth(),
        frame_digest: 0,
    };
    frame.seal_digest();
    assert!(frame.has_valid_digest());

    // Reconnect JSON roundtrip preserves exact parity and digest.
    let wire = serde_json::to_string(&frame).expect("encode");
    let decoded: RelayedMechanicsFrame = serde_json::from_str(&wire).expect("decode");
    assert!(verify_reconnect_frame_parity(&frame, &decoded));

    let mut tampered = decoded;
    tampered.monarch_seat = Some(3);
    assert!(!verify_reconnect_frame_parity(&frame, &tampered));

    let decks = sample_pod_decklists();

    // Closed visibility: Seat 0 sees own decklist/hand/library ONLY; opponents fully redacted.
    let p0_view = project_mechanics_for_recipient(
        &frame,
        &decks,
        DecklistVisibility::Closed,
        Some(0),
        false,
        false,
    );
    assert!(!p0_view.is_spectator);
    assert!(!p0_view.decklists[0].decklist_redacted);
    assert!(!p0_view.decklists[0].hidden_zones_redacted);
    for seat in 1usize..4 {
        assert!(p0_view.decklists[seat].decklist_redacted);
        assert!(p0_view.decklists[seat].hidden_zones_redacted);
        assert!(p0_view.decklists[seat].commanders.is_empty());
        assert!(p0_view.decklists[seat].decklist_cards.is_empty());
        assert!(p0_view.decklists[seat].hand_cards.is_empty());
        assert!(p0_view.decklists[seat].library_order.is_empty());
    }

    // Spectator with reveal_commanders_only: sees commanders + public mechanics, ZERO secrets.
    let spec_view = project_mechanics_for_recipient(
        &frame,
        &decks,
        DecklistVisibility::Closed,
        None,
        false,
        true,
    );
    assert!(spec_view.is_spectator);
    assert!(spec_view.mechanics.has_valid_digest());
    for deck in &spec_view.decklists {
        assert!(deck.decklist_redacted);
        assert!(deck.hidden_zones_redacted);
        assert_eq!(deck.commanders.len(), 1);
        assert!(deck.decklist_cards.is_empty());
        assert!(deck.hand_cards.is_empty());
        assert!(deck.library_order.is_empty());
    }

    // Open visibility: spectator may see decklists, NEVER hands or library order.
    let open_spec = project_mechanics_for_recipient(
        &frame,
        &decks,
        DecklistVisibility::Open,
        None,
        false,
        false,
    );
    for deck in &open_spec.decklists {
        assert!(!deck.decklist_redacted);
        assert!(deck.hidden_zones_redacted);
        assert_eq!(deck.decklist_cards.len(), 1);
        assert!(deck.hand_cards.is_empty());
        assert!(deck.library_order.is_empty());
    }

    // Simulate CR 724.4 Monarch transfer when Seat 1 leaves game.
    ledger.on_player_left_game(p2, Some(p3));
    assert_eq!(ledger.monarch.current(), Some(p3));
    assert_eq!(ledger.initiative.holder(), Some(p3));
}
