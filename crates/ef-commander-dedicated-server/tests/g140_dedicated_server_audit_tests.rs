//! Targeted regression tests for `ef_commander_dedicated_server` audit hardening.

#![forbid(unsafe_code)]

use ef_commander_dedicated_server::room::RoomState;
use ef_commander_dedicated_server::{CreateRoomRequest, RoomId};
use ef_commander_live_session::DeckId;
use ef_format_ruleset_engine::{
    AnteRulesetMode, DecklistVisibility, FormatId, LobbyRulesetOverride,
};

fn make_room_req(name: &str, creator: &str) -> CreateRoomRequest {
    CreateRoomRequest {
        name: name.to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 600,
        creator_name: creator.to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(42),
    }
}

#[test]
fn disconnect_drop_preserves_token_while_force_leave_rotates_token() {
    let (mut room, seat0_token) = RoomState::new(
        RoomId::new("r-audit-1"),
        make_room_req("Audit Pod", "Host"),
        1,
        42,
    )
    .expect("create room");
    let (_, seat1_token) = room
        .join_player(2, "Guest".to_owned(), None, DeckId::BelobogCitadel, None)
        .expect("join seat 1");
    room.start_match(0).expect("start match");

    // Unintentional socket drop preserves reconnect token.
    assert!(room.disconnect_seat(1, 2, false));
    assert!(room.reconnect_player(3, 1, &seat1_token).is_ok());

    // Explicit leave (force_vacate == true) rotates the token so the old token fails closed.
    assert!(room.disconnect_seat(0, 1, true));
    let err = room
        .reconnect_player(4, 0, &seat0_token)
        .expect_err("old token must be rejected after explicit leave");
    assert!(err.is_ascii());
    assert!(err.contains("invalid seat or reconnect token"));

    // Seat 1 remains connected and unaffected.
    assert!(room.seats[1].as_ref().is_some_and(|s| s.connected));
}

#[test]
fn swap_seats_clears_ante_consent_fail_closed() {
    let (mut room, _) = RoomState::new(
        RoomId::new("r-audit-2"),
        make_room_req("Ante Pod", "Host"),
        1,
        77,
    )
    .expect("create room");
    room.join_player(2, "Guest".to_owned(), None, DeckId::BelobogCitadel, None)
        .expect("join seat 1");

    room.update_rule0_override(
        0,
        LobbyRulesetOverride {
            ante_mode: Some(AnteRulesetMode::EnabledUnanimousOnly),
            ..LobbyRulesetOverride::default()
        },
    )
    .expect("enable opt-in ante");
    room.set_ante_consent(0, true).expect("seat 0 consent");
    room.set_ante_consent(1, true).expect("seat 1 consent");
    assert_eq!(room.ante.seat_consent.len(), 2);

    room.swap_seats(0, 0, 1).expect("swap seats 0 and 1");
    assert!(!room.ante.seat_consent.contains_key(&0));
    assert!(!room.ante.seat_consent.contains_key(&1));
    assert_eq!(room.admin_seat, Some(1));
}

#[test]
fn closed_visibility_redacts_peer_and_spectator_decklists() {
    let (mut room, _) = RoomState::new(
        RoomId::new("r-audit-3"),
        make_room_req("Closed Pod", "Host"),
        1,
        99,
    )
    .expect("create room");
    room.join_player(2, "Guest".to_owned(), None, DeckId::BelobogCitadel, None)
        .expect("join seat 1");
    assert_eq!(
        room.effective_ruleset.decklist_visibility,
        DecklistVisibility::Closed
    );

    let (vis_peer, peer_entries) = room.seat_decklists_for_viewer(Some(0));
    assert_eq!(vis_peer, DecklistVisibility::Closed);
    assert!(!peer_entries[0].decklist_redacted);
    assert!(peer_entries[0].visible_decklist.is_some());
    assert!(peer_entries[1].decklist_redacted);
    assert!(peer_entries[1].visible_decklist.is_none());

    let (vis_spec, spec_entries) = room.seat_decklists_for_viewer(None);
    assert_eq!(vis_spec, DecklistVisibility::Closed);
    assert!(spec_entries.iter().all(|e| e.decklist_redacted));
    assert!(spec_entries.iter().all(|e| e.visible_decklist.is_none()));
}
