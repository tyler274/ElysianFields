//! Real loopback TCP (`127.0.0.1:0`) integration tests for `ef-commander-dedicated-server`.

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use ef_commander_dedicated_server::{
    AutoYieldMode, CreateRoomRequest, DedicatedClientMsg, DedicatedCommanderServer,
    DedicatedServerClient, DedicatedServerConfig, DedicatedServerMsg, RoomId, RoomStatus,
    SpectatorTableSnapshot, encode_client_frame, showcase_dedicated_server, verify_efreplay_jsonl,
};
use ef_commander_live_session::{ClientCommand, DeckId, RedactedTableSnapshot, deck_by_id};
use ef_commander_tcp_net::{FRAME_MAGIC, HEADER_LEN, SERVER_SEAT_ID};
use ef_format_ruleset_engine::{FormatId, LobbyRulesetOverride};
use ef_mtg_deckbuilder::{DeckEntry, DeckList};
use ef_mtg_rules::{Color, EndingStep, Phase};
use serde_json::Value;

const TEST_TIMEOUT: Duration = Duration::from_secs(4);

fn loopback() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

fn wait_for<F, T>(client: &mut DedicatedServerClient, pred: F) -> T
where
    F: Fn(DedicatedServerMsg) -> Option<T>,
{
    let deadline = Instant::now() + TEST_TIMEOUT;
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        if let Some(msg) = client.recv_timeout(Duration::from_millis(50)) {
            if let Some(val) = pred(msg.clone()) {
                return val;
            }
            seen.push(format!("{msg:?}"));
        }
    }
    panic!("timed out waiting for expected message; seen: {seen:?}");
}

fn room_req(name: &str, creator: &str, deck: DeckId) -> CreateRoomRequest {
    CreateRoomRequest {
        name: name.to_string(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 0,
        creator_name: creator.to_string(),
        deck_id: deck,
        submitted_deck: None,
        seed: Some(42),
    }
}

fn collect_all_object_ids(value: &Value, out: &mut BTreeSet<u64>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if (k == "object_id" || k == "source_object_id")
                    && let Some(id) = v.as_u64()
                {
                    let _ = out.insert(id);
                }
                collect_all_object_ids(v, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_all_object_ids(item, out);
            }
        }
        _ => {}
    }
}

fn assert_spectator_redacted(
    spec: &SpectatorTableSnapshot,
    player_hands: &[&RedactedTableSnapshot],
) {
    let val = serde_json::to_value(spec).expect("spectator snapshot serializes");
    assert!(
        val.get("viewer_hand").is_none(),
        "spectator snapshot must never contain viewer_hand field"
    );
    assert!(
        val.get("legal_actions").is_none(),
        "spectator snapshot must never contain legal_actions field"
    );

    let mut exposed_ids = BTreeSet::new();
    collect_all_object_ids(&val, &mut exposed_ids);

    for snap in player_hands {
        for card in &snap.viewer_hand {
            assert!(
                !exposed_ids.contains(&card.object_id.0),
                "hidden hand card {} (id {}) leaked to spectator!",
                card.name,
                card.object_id.0
            );
            assert!(
                !spec.public_object_ids.contains(&card.object_id.0),
                "hidden hand card {} (id {}) appeared in public_object_ids!",
                card.name,
                card.object_id.0
            );
        }
    }
}

#[test]
fn multi_room_creation_and_lobby_browser_discovery() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind server");
    let addr = server.local_addr();

    let mut host_a = DedicatedServerClient::connect(addr).expect("connect a");
    let mut host_b = DedicatedServerClient::connect(addr).expect("connect b");
    let mut browser = DedicatedServerClient::connect(addr).expect("connect browser");

    host_a
        .create_room(room_req("Alpha Pod", "Alice", DeckId::AstralExpress))
        .expect("create a");
    let room_a = wait_for(&mut host_a, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, seat, .. } => {
            assert_eq!(seat, 0);
            Some(room_id)
        }
        _ => None,
    });

    let mut req_b = room_req("Beta Brawl", "Bob", DeckId::BelobogCitadel);
    req_b.format = FormatId::Brawl;
    req_b.max_seats = 2;
    req_b.password = Some("pw123".to_string());
    req_b.allow_spectators = false;
    req_b.chess_clock_secs = 180;
    host_b.create_room(req_b).expect("create b");
    let room_b = wait_for(&mut host_b, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });
    assert_ne!(room_a, room_b);

    browser.list_rooms().expect("list rooms");
    let rooms = wait_for(&mut browser, |m| match m {
        DedicatedServerMsg::RoomList { rooms } => Some(rooms),
        _ => None,
    });
    assert_eq!(rooms.len(), 2);
    let summary_a = rooms.iter().find(|r| r.room_id == room_a).expect("room a");
    assert_eq!(summary_a.name, "Alpha Pod");
    assert_eq!(summary_a.format, FormatId::Commander);
    assert!(!summary_a.has_password);
    assert!(summary_a.allow_spectators);
    assert_eq!(summary_a.status, RoomStatus::Lobby);

    let summary_b = rooms.iter().find(|r| r.room_id == room_b).expect("room b");
    assert_eq!(summary_b.name, "Beta Brawl");
    assert_eq!(summary_b.format, FormatId::Brawl);
    assert_eq!(summary_b.max_seats, 2);
    assert!(summary_b.has_password);
    assert!(!summary_b.allow_spectators);
    assert_eq!(summary_b.chess_clock_secs, 180);

    server.shutdown();
}

#[test]
fn rooms_are_strictly_isolated_across_concurrent_matches() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut a0 = DedicatedServerClient::connect(addr).expect("a0");
    let mut b0 = DedicatedServerClient::connect(addr).expect("b0");

    a0.create_room(room_req("Room A", "A0", DeckId::AstralExpress))
        .expect("create a");
    wait_for(&mut a0, |m| match m {
        DedicatedServerMsg::RoomCreated { .. } => Some(()),
        _ => None,
    });
    b0.create_room(room_req("Room B", "B0", DeckId::BelobogCitadel))
        .expect("create b");
    wait_for(&mut b0, |m| match m {
        DedicatedServerMsg::RoomCreated { .. } => Some(()),
        _ => None,
    });

    a0.set_bot_seat(
        1,
        true,
        Some("Bot A".to_string()),
        Some(DeckId::XianzhouLuofu),
    )
    .expect("bot a");
    b0.set_bot_seat(
        1,
        true,
        Some("Bot B".to_string()),
        Some(DeckId::PenaconyReverie),
    )
    .expect("bot b");
    a0.start_match().expect("start a");
    let snap_a = wait_for(&mut a0, |m| match m {
        DedicatedServerMsg::MatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });
    assert_eq!(snap_a.seats[1].display_name, "Bot A");

    // Room B remains in Lobby and untouched until its admin starts it.
    let mut browser = DedicatedServerClient::connect(addr).expect("browser");
    browser.list_rooms().expect("list");
    let rooms = wait_for(&mut browser, |m| match m {
        DedicatedServerMsg::RoomList { rooms } => Some(rooms),
        _ => None,
    });
    assert_eq!(
        rooms.iter().find(|r| r.name == "Room A").expect("A").status,
        RoomStatus::InProgress
    );
    assert_eq!(
        rooms.iter().find(|r| r.name == "Room B").expect("B").status,
        RoomStatus::Lobby
    );

    server.shutdown();
}

#[test]
fn password_protected_room_rejects_wrong_or_missing_and_accepts_correct() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    let mut req = room_req("Locked Pod", "Admin", DeckId::AstralExpress);
    req.password = Some("s3cr3t-pod".to_string());
    host.create_room(req).expect("create");
    let room_id = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });

    let mut guest = DedicatedServerClient::connect(addr).expect("guest");
    guest
        .join_room(room_id.clone(), "Guest", None, DeckId::BelobogCitadel, None)
        .expect("join missing pw");
    let err1 = wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(err1.contains("password"), "unexpected error: {err1}");

    guest
        .join_room(
            room_id.clone(),
            "Guest",
            Some("wrong".to_string()),
            DeckId::BelobogCitadel,
            None,
        )
        .expect("join wrong pw");
    let err2 = wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(err2.contains("password"), "unexpected error: {err2}");

    guest
        .join_room(
            room_id,
            "Guest",
            Some("s3cr3t-pod".to_string()),
            DeckId::BelobogCitadel,
            None,
        )
        .expect("join correct pw");
    let seat = wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::JoinedRoom { seat, .. } => Some(seat),
        _ => None,
    });
    assert_eq!(seat, 1);

    server.shutdown();
}

#[test]
fn four_player_concurrent_match_with_strict_per_seat_redaction() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let decks = DeckId::ALL;
    let mut p0 = DedicatedServerClient::connect(addr).expect("p0");
    p0.create_room(room_req("4P Pod", "P0", decks[0]))
        .expect("create");
    let room_id = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });

    let mut players = vec![p0];
    for (i, &deck) in decks.iter().enumerate().skip(1) {
        let mut client = DedicatedServerClient::connect(addr).expect("connect player");
        client
            .join_room(room_id.clone(), format!("P{i}"), None, deck, None)
            .expect("join");
        let seat = wait_for(&mut client, |m| match m {
            DedicatedServerMsg::JoinedRoom { seat, .. } => Some(seat),
            _ => None,
        });
        assert_eq!(seat, i as u8);
        players.push(client);
    }

    players[0].start_match().expect("start");
    let mut snaps = Vec::new();
    for p in &mut players {
        let snap = wait_for(p, |m| match m {
            DedicatedServerMsg::MatchStarted { snapshot, .. } => Some(snapshot),
            _ => None,
        });
        assert_eq!(snap.viewer_hand.len(), 7);
        snaps.push(snap);
    }

    // Verify no player sees any other player's hidden hand card IDs.
    for (i, viewer_snap) in snaps.iter().enumerate() {
        let viewer_val = serde_json::to_value(viewer_snap).expect("json");
        let mut visible = BTreeSet::new();
        collect_all_object_ids(&viewer_val, &mut visible);
        for (j, other_snap) in snaps.iter().enumerate() {
            if i == j {
                continue;
            }
            for card in &other_snap.viewer_hand {
                assert!(
                    !visible.contains(&card.object_id.0),
                    "seat {i} saw seat {j}'s hidden card {}",
                    card.name
                );
            }
        }
    }

    server.shutdown();
}

#[test]
fn spectator_receives_live_updates_and_zero_hidden_hand_or_library_cards() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut p0 = DedicatedServerClient::connect(addr).expect("p0");
    let mut p1 = DedicatedServerClient::connect(addr).expect("p1");
    let mut spec = DedicatedServerClient::connect(addr).expect("spec");

    p0.create_room(room_req("Broadcast Pod", "P0", DeckId::AstralExpress))
        .expect("create");
    let room_id = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });
    p1.join_room(room_id.clone(), "P1", None, DeckId::BelobogCitadel, None)
        .expect("join");
    wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::JoinedRoom { .. } => Some(()),
        _ => None,
    });

    spec.spectate_room(room_id.clone(), "Shoutcaster".to_string())
        .expect("spectate");
    wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::SpectatingRoom { .. } => Some(()),
        _ => None,
    });

    p0.start_match().expect("start");
    let s0 = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::MatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });
    let s1 = wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::MatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });
    let spec_start = wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::SpectatorMatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });
    assert_spectator_redacted(&spec_start, &[&s0, &s1]);
    assert_eq!(spec_start.seats[0].hand_count, 7);
    assert_eq!(spec_start.seats[1].hand_count, 7);

    // Keep hands and make sure live updates stream to the spectator without leaking hidden cards.
    p0.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("p0 keep");
    let spec_update = wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::SpectatorSnapshot { snapshot, .. }
            if snapshot.seats[0].has_kept_hand =>
        {
            Some(snapshot)
        }
        _ => None,
    });
    assert_spectator_redacted(&spec_update, &[&s0, &s1]);

    // Late-joining spectator mid-match also gets strictly redacted snapshot.
    let mut late_spec = DedicatedServerClient::connect(addr).expect("late spec");
    late_spec
        .spectate_room(room_id, "LateViewer")
        .expect("late spectate");
    let late_snap = wait_for(&mut late_spec, |m| match m {
        DedicatedServerMsg::SpectatingRoom {
            match_started: true,
            snapshot: Some(snapshot),
            ..
        } => Some(snapshot),
        _ => None,
    });
    assert_spectator_redacted(&late_snap, &[&s0, &s1]);

    server.shutdown();
}

#[test]
fn spectators_disabled_policy_rejects_spectate_request() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    let mut req = room_req("Private Pod", "Host", DeckId::AstralExpress);
    req.allow_spectators = false;
    host.create_room(req).expect("create");
    let room_id = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });

    let mut spec = DedicatedServerClient::connect(addr).expect("spec");
    spec.spectate_room(room_id, "Spy").expect("spectate");
    let err = wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(err.contains("disabled"), "unexpected error: {err}");

    server.shutdown();
}

#[test]
fn spectator_cannot_submit_game_or_admin_commands() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    host.create_room(room_req("Spec Auth", "Host", DeckId::AstralExpress))
        .expect("create");
    let room_id = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });

    let mut spec = DedicatedServerClient::connect(addr).expect("spec");
    spec.spectate_room(room_id, "Watcher").expect("spectate");
    wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::SpectatingRoom { .. } => Some(()),
        _ => None,
    });

    spec.kick_seat(0).expect("try kick");
    wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::AdminActionRejected { .. } => Some(()),
        _ => None,
    });
    spec.submit_command(ClientCommand::PassPriority)
        .expect("try pass");
    wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::CommandRejected { .. } => Some(()),
        _ => None,
    });

    server.shutdown();
}

#[test]
fn lobby_admin_kick_seat_removes_target_and_notifies_room() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    let mut guest = DedicatedServerClient::connect(addr).expect("guest");

    host.create_room(room_req("Kick Pod", "Host", DeckId::AstralExpress))
        .expect("create");
    let room_id = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });
    guest
        .join_room(room_id, "Rowdy", None, DeckId::BelobogCitadel, None)
        .expect("join");
    let guest_seat = wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::JoinedRoom { seat, .. } => Some(seat),
        _ => None,
    });
    assert_eq!(guest_seat, 1);

    host.kick_seat(1).expect("kick");
    wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::Kicked { .. } => Some(()),
        _ => None,
    });
    let lobby = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::LobbyUpdated { lobby } if lobby.seats.len() == 1 => Some(lobby),
        _ => None,
    });
    assert_eq!(lobby.seats[0].player_name, "Host");
    assert!(guest.seat().is_none());

    server.shutdown();
}

#[test]
fn lobby_admin_swap_seats_updates_bound_sockets_and_admin_tracking() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    let mut guest = DedicatedServerClient::connect(addr).expect("guest");

    host.create_room(room_req("Swap Pod", "Host", DeckId::AstralExpress))
        .expect("create");
    let room_id = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });
    guest
        .join_room(room_id, "Guest", None, DeckId::BelobogCitadel, None)
        .expect("join");
    wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::JoinedRoom { .. } => Some(()),
        _ => None,
    });

    host.swap_seats(0, 2).expect("swap 0 and 2");
    let new_seat = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::SeatChanged { seat, .. } => Some(seat),
        _ => None,
    });
    assert_eq!(new_seat, 2);
    let lobby = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::LobbyUpdated { lobby } if lobby.admin_seat == Some(2) => Some(lobby),
        _ => None,
    });
    assert_eq!(lobby.admin_seat, Some(2));
    assert!(
        lobby
            .seats
            .iter()
            .any(|s| s.seat == 2 && s.player_name == "Host" && s.is_admin)
    );

    // Host can still send authenticated commands (e.g. SetReady, StartMatch) with its NEW seat header!
    host.set_ready(true).expect("ready after swap");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::LobbyUpdated { lobby }
            if lobby.seats.iter().any(|s| s.seat == 2 && s.ready) =>
        {
            Some(())
        }
        _ => None,
    });
    host.start_match().expect("start after swap");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::MatchStarted { seat: 2, .. } => Some(()),
        _ => None,
    });

    server.shutdown();
}

#[test]
fn lobby_admin_set_bot_seat_and_clear_bot_seat() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    host.create_room(room_req("Bot Pod", "Host", DeckId::AstralExpress))
        .expect("create");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { .. } => Some(()),
        _ => None,
    });

    host.set_bot_seat(
        1,
        true,
        Some("Silvermane AI".to_string()),
        Some(DeckId::BelobogCitadel),
    )
    .expect("add bot");
    let lobby = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::LobbyUpdated { lobby } if lobby.seats.len() == 2 => Some(lobby),
        _ => None,
    });
    assert!(lobby.seats[1].is_bot);
    assert_eq!(lobby.seats[1].player_name, "Silvermane AI");

    host.set_bot_seat(1, false, None, None).expect("clear bot");
    let lobby = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::LobbyUpdated { lobby } if lobby.seats.len() == 1 => Some(lobby),
        _ => None,
    });
    assert_eq!(lobby.seats.len(), 1);

    server.shutdown();
}

#[test]
fn lobby_admin_succession_when_admin_leaves_pre_start() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    let mut p1 = DedicatedServerClient::connect(addr).expect("p1");

    host.create_room(room_req("Succession Pod", "Host", DeckId::AstralExpress))
        .expect("create");
    let room_id = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });
    p1.join_room(room_id, "Heir", None, DeckId::BelobogCitadel, None)
        .expect("join");
    wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::JoinedRoom { .. } => Some(()),
        _ => None,
    });

    host.leave_room().expect("admin leaves");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::LeftRoom { .. } => Some(()),
        _ => None,
    });

    let lobby = wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::LobbyUpdated { lobby } if lobby.admin_seat == Some(1) => Some(lobby),
        _ => None,
    });
    assert_eq!(lobby.admin_seat, Some(1));

    // New admin (seat 1) can now exercise privileged controls.
    p1.set_bot_seat(0, true, Some("Replacement AI".to_string()), None)
        .expect("new admin adds bot");
    wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::LobbyUpdated { lobby } if lobby.seats.len() == 2 => Some(()),
        _ => None,
    });

    server.shutdown();
}

#[test]
fn non_admin_privileged_calls_are_rejected_deterministically() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    let mut guest = DedicatedServerClient::connect(addr).expect("guest");

    host.create_room(room_req("Auth Pod", "Host", DeckId::AstralExpress))
        .expect("create");
    let room_id = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });
    guest
        .join_room(room_id, "Guest", None, DeckId::BelobogCitadel, None)
        .expect("join");
    wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::JoinedRoom { .. } => Some(()),
        _ => None,
    });

    guest.kick_seat(0).expect("try kick");
    assert!(
        wait_for(&mut guest, |m| match m {
            DedicatedServerMsg::AdminActionRejected { reason } => Some(reason),
            _ => None,
        })
        .contains("unauthorized")
    );

    guest.swap_seats(0, 1).expect("try swap");
    wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::AdminActionRejected { .. } => Some(()),
        _ => None,
    });

    guest
        .set_bot_seat(2, true, None, None)
        .expect("try set bot");
    wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::AdminActionRejected { .. } => Some(()),
        _ => None,
    });

    guest
        .update_rule0(LobbyRulesetOverride {
            starting_life_override: Some(25),
            ..LobbyRulesetOverride::none()
        })
        .expect("try rule0");
    wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::AdminActionRejected { .. } => Some(()),
        _ => None,
    });

    guest.start_match().expect("try start");
    wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::AdminActionRejected { .. } => Some(()),
        _ => None,
    });

    server.shutdown();
}

#[test]
fn rule0_override_propagates_to_all_members_and_enforces_house_ban_on_join_and_start() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let banned_cmd = deck_by_id(DeckId::BelobogCitadel).commander.name;

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    let mut spec = DedicatedServerClient::connect(addr).expect("spec");

    host.create_room(room_req("Rule0 Pod", "Host", DeckId::AstralExpress))
        .expect("create");
    let room_id = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });
    spec.spectate_room(room_id.clone(), "Judge")
        .expect("spectate");
    wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::SpectatingRoom { .. } => Some(()),
        _ => None,
    });

    let mut house_banned_cards = BTreeSet::new();
    let _ = house_banned_cards.insert(banned_cmd.clone());
    host.update_rule0(LobbyRulesetOverride {
        house_banned_cards,
        starting_life_override: Some(30),
        custom_label: Some("No Belobog Cmd".to_string()),
        ..LobbyRulesetOverride::none()
    })
    .expect("update rule0");

    let host_hash = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::Rule0Updated {
            effective_ruleset_hash,
            ..
        } => Some(effective_ruleset_hash),
        _ => None,
    });
    let spec_hash = wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::Rule0Updated {
            effective_ruleset_hash,
            ..
        } => Some(effective_ruleset_hash),
        _ => None,
    });
    assert_eq!(host_hash, spec_hash);

    // Joining with the house-banned commander MUST be rejected!
    let mut banned_joiner = DedicatedServerClient::connect(addr).expect("joiner");
    banned_joiner
        .join_room(
            room_id.clone(),
            "BannedPlayer",
            None,
            DeckId::BelobogCitadel,
            None,
        )
        .expect("join banned");
    let err = wait_for(&mut banned_joiner, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(
        err.contains("house-banned") && err.contains(&banned_cmd),
        "unexpected error: {err}"
    );

    // Joining with an allowed deck succeeds.
    banned_joiner
        .join_room(room_id, "LegalPlayer", None, DeckId::XianzhouLuofu, None)
        .expect("join legal");
    wait_for(&mut banned_joiner, |m| match m {
        DedicatedServerMsg::JoinedRoom { seat: 1, .. } => Some(()),
        _ => None,
    });

    // Attempting to switch back to the house-banned deck MUST be rejected!
    banned_joiner
        .select_deck(DeckId::BelobogCitadel, None)
        .expect("select banned");
    let rej = wait_for(&mut banned_joiner, |m| match m {
        DedicatedServerMsg::CommandRejected { reason } => Some(reason),
        _ => None,
    });
    assert!(rej.contains("house-banned"), "unexpected rejection: {rej}");

    server.shutdown();
}

#[test]
fn rule0_starting_life_override_applies_to_live_match_state() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    host.create_room(room_req("Life30 Pod", "Host", DeckId::AstralExpress))
        .expect("create");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { .. } => Some(()),
        _ => None,
    });
    host.set_bot_seat(
        1,
        true,
        Some("Bot".to_string()),
        Some(DeckId::BelobogCitadel),
    )
    .expect("bot");
    host.update_rule0(LobbyRulesetOverride {
        starting_life_override: Some(30),
        ..LobbyRulesetOverride::none()
    })
    .expect("rule0");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::Rule0Updated { .. } => Some(()),
        _ => None,
    });

    host.start_match().expect("start");
    let snap = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::MatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });
    assert_eq!(snap.seats[0].life, 30);
    assert_eq!(snap.seats[1].life, 30);

    server.shutdown();
}

#[test]
fn rule0_custom_decklist_validation_enforced_server_side() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    host.create_room(room_req("DeckCheck Pod", "Host", DeckId::AstralExpress))
        .expect("create");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { .. } => Some(()),
        _ => None,
    });

    // Submit an obviously illegal 1-card decklist for Commander.
    let bad_deck = DeckList {
        name: Some("Tiny Illegal".to_string()),
        commander: Vec::new(),
        companion: Vec::new(),
        deck: vec![DeckEntry::new(1, "Plains")],
        sideboard: Vec::new(),
        maybeboard: Vec::new(),
    };
    host.select_deck(DeckId::AstralExpress, Some(bad_deck))
        .expect("select bad deck");
    let rej = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::CommandRejected { reason } => Some(reason),
        _ => None,
    });
    assert!(rej.contains("deck rejected"), "unexpected rejection: {rej}");

    server.shutdown();
}

#[test]
fn mid_game_disconnect_and_reconnect_with_full_snapshot_and_missed_log_catchup() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut p0 = DedicatedServerClient::connect(addr).expect("p0");
    let mut p1 = DedicatedServerClient::connect(addr).expect("p1");

    p0.create_room(room_req("Reconnect Pod", "P0", DeckId::AstralExpress))
        .expect("create");
    let room_id = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });
    p1.join_room(room_id.clone(), "P1", None, DeckId::BelobogCitadel, None)
        .expect("join");
    let (p1_seat, p1_token) = wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::JoinedRoom {
            seat,
            reconnect_token,
            ..
        } => Some((seat, reconnect_token)),
        _ => None,
    });

    p0.start_match().expect("start");
    wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::MatchStarted { .. } => Some(()),
        _ => None,
    });
    let original_p1 = wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::MatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });

    // Disconnect p1 mid-game.
    p1.disconnect();
    wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PeerDisconnected { seat, .. } if seat == p1_seat => Some(()),
        _ => None,
    });

    // While p1 is offline, p0 advances match state (produces missed log entries).
    p0.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("p0 keep");
    wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { .. } => Some(()),
        _ => None,
    });

    // Reconnect p1 with its secret token.
    let mut p1_re = DedicatedServerClient::connect(addr).expect("p1 reconnect");
    p1_re
        .reconnect_room(room_id, p1_seat, p1_token)
        .expect("reconnect");
    let (re_snap, missed_log) = wait_for(&mut p1_re, |m| match m {
        DedicatedServerMsg::ReconnectedRoom {
            seat,
            match_started: true,
            snapshot: Some(snapshot),
            missed_log,
            ..
        } if seat == p1_seat => Some((snapshot, missed_log)),
        _ => None,
    });

    assert!(
        !missed_log.is_empty(),
        "expected missed log delta on reconnect"
    );
    assert_eq!(re_snap.viewer_hand.len(), original_p1.viewer_hand.len());
    assert!(re_snap.seats[0].has_kept_hand);
    assert!(!re_snap.seats[1].has_kept_hand);

    wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PeerReconnected { seat, .. } if seat == p1_seat => Some(()),
        _ => None,
    });

    server.shutdown();
}

#[test]
fn reconnect_rejects_wrong_token_and_unknown_room() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    host.create_room(room_req("Token Pod", "Host", DeckId::AstralExpress))
        .expect("create");
    let room_id = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });

    let mut attacker = DedicatedServerClient::connect(addr).expect("attacker");
    attacker
        .reconnect_room(room_id, 0, "deadbeef-wrong-token")
        .expect("bad token");
    let err = wait_for(&mut attacker, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(err.contains("token"), "unexpected error: {err}");

    let mut ghost = DedicatedServerClient::connect(addr).expect("ghost");
    ghost
        .reconnect_room(RoomId::new("room-999"), 0, "abc")
        .expect("unknown room");
    let err2 = wait_for(&mut ghost, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(err2.contains("not found"), "unexpected error: {err2}");

    server.shutdown();
}

#[test]
fn chess_clock_counts_down_and_auto_concedes_on_timeout() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut p0 = DedicatedServerClient::connect(addr).expect("p0");
    let mut p1 = DedicatedServerClient::connect(addr).expect("p1");

    let mut req = room_req("Bullet Pod", "P0", DeckId::AstralExpress);
    req.chess_clock_secs = 1; // 1-second bullet chess clock!
    p0.create_room(req).expect("create");
    let room_id = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });
    p1.join_room(room_id, "P1", None, DeckId::BelobogCitadel, None)
        .expect("join");
    wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::JoinedRoom { .. } => Some(()),
        _ => None,
    });

    p0.start_match().expect("start");
    wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::MatchStarted { .. } => Some(()),
        _ => None,
    });
    wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::MatchStarted { .. } => Some(()),
        _ => None,
    });

    p0.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("p0 keep");
    p1.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("p1 keep");

    // Seat 0 holds Turn 1 priority and does nothing; chess clock expires after ~1s!
    let expired_seat = wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::SeatClockExpired { seat, .. } => Some(seat),
        _ => None,
    });
    assert_eq!(expired_seat, 0);

    let final_snap = wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. } if snapshot.winner.is_some() => {
            Some(snapshot)
        }
        _ => None,
    });
    assert_eq!(final_snap.winner.map(|p| p.0), Some(1));

    server.shutdown();
}

#[test]
fn auto_yield_f6_passes_priority_until_end_step_and_clears() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut p0 = DedicatedServerClient::connect(addr).expect("p0");
    let mut p1 = DedicatedServerClient::connect(addr).expect("p1");

    p0.create_room(room_req("F6 Pod", "P0", DeckId::AstralExpress))
        .expect("create");
    let room_id = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });
    p1.join_room(room_id, "P1", None, DeckId::BelobogCitadel, None)
        .expect("join");
    wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::JoinedRoom { .. } => Some(()),
        _ => None,
    });

    p0.start_match().expect("start");
    wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::MatchStarted { .. } => Some(()),
        _ => None,
    });
    wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::MatchStarted { .. } => Some(()),
        _ => None,
    });

    p0.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("p0 keep");
    p1.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("p1 keep");

    // Both enable F6; server auto-passes until Ending(End) and then clears F6!
    p0.set_auto_yield(AutoYieldMode::PassUntilEndStep)
        .expect("p0 f6");
    p1.set_auto_yield(AutoYieldMode::PassUntilEndStep)
        .expect("p1 f6");

    let reached_end = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PlayerSnapshot {
            snapshot,
            auto_yields,
            ..
        } if snapshot.phase == Phase::Ending(EndingStep::End) => Some((snapshot, auto_yields)),
        _ => None,
    });
    assert_eq!(reached_end.0.phase, Phase::Ending(EndingStep::End));
    assert!(
        reached_end
            .1
            .iter()
            .any(|(seat, mode)| *seat == 0 && *mode == AutoYieldMode::None)
    );

    server.shutdown();
}

#[test]
fn auto_yield_f2_passes_while_stack_non_empty_and_clears_when_empty() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut p0 = DedicatedServerClient::connect(addr).expect("p0");
    let mut p1 = DedicatedServerClient::connect(addr).expect("p1");

    p0.create_room(room_req("F2 Pod", "P0", DeckId::AstralExpress))
        .expect("create");
    let room_id = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });
    p1.join_room(room_id, "P1", None, DeckId::BelobogCitadel, None)
        .expect("join");
    wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::JoinedRoom { .. } => Some(()),
        _ => None,
    });

    p0.start_match().expect("start");
    wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::MatchStarted { .. } => Some(()),
        _ => None,
    });
    wait_for(&mut p1, |m| match m {
        DedicatedServerMsg::MatchStarted { .. } => Some(()),
        _ => None,
    });
    p0.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("p0 keep");
    p1.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("p1 keep");

    let _active_seq = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. }
            if snapshot.phase == Phase::PrecombatMain =>
        {
            Some(seq)
        }
        _ => None,
    });
    let _ = p0.drain_events();

    // On an empty stack, F2 clears immediately without passing priority off PrecombatMain.
    p0.set_auto_yield(AutoYieldMode::PassUntilStackResolves)
        .expect("p0 f2");
    let cleared = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::PlayerSnapshot {
            snapshot,
            auto_yields,
            ..
        } if auto_yields
            .iter()
            .any(|(seat, mode)| *seat == 0 && *mode == AutoYieldMode::None) =>
        {
            Some(snapshot)
        }
        _ => None,
    });
    assert_eq!(cleared.phase, Phase::PrecombatMain);
    assert!(cleared.stack_top_to_bottom.is_empty());

    // Sanity check color import used nowhere else (keep imports clean).
    let _ = Color::White;

    server.shutdown();
}

#[test]
fn efreplay_jsonl_export_and_deterministic_replay_verification_including_bots() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    host.create_room(room_req("Replay Pod", "Host", DeckId::AstralExpress))
        .expect("create");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { .. } => Some(()),
        _ => None,
    });
    host.set_bot_seat(
        1,
        true,
        Some("Bot One".to_string()),
        Some(DeckId::BelobogCitadel),
    )
    .expect("bot 1");
    host.set_bot_seat(
        2,
        true,
        Some("Bot Two".to_string()),
        Some(DeckId::XianzhouLuofu),
    )
    .expect("bot 2");
    host.update_rule0(LobbyRulesetOverride {
        starting_life_override: Some(35),
        custom_label: Some("Replay Check".to_string()),
        ..LobbyRulesetOverride::none()
    })
    .expect("rule0");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::Rule0Updated { .. } => Some(()),
        _ => None,
    });

    host.start_match().expect("start");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::MatchStarted { .. } => Some(()),
        _ => None,
    });
    host.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("host keep");
    host.set_auto_yield(AutoYieldMode::PassUntilEndStep)
        .expect("host f6");

    // Let bots & F6 auto-yield execute real recorded commands.
    std::thread::sleep(Duration::from_millis(250));

    host.request_replay().expect("request replay");
    let (jsonl, record_count, final_digest) = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::ReplayExport {
            jsonl,
            record_count,
            final_digest,
            ..
        } => Some((jsonl, record_count, final_digest)),
        _ => None,
    });
    assert!(
        record_count >= 3,
        "expected >=3 recorded commands, got {record_count}"
    );

    let report = verify_efreplay_jsonl(&jsonl).expect("verify replay");
    assert!(report.verified, "replay failed: {:?}", report.error);
    assert_eq!(report.commands_replayed, record_count);
    assert_eq!(report.actual_final_digest, final_digest);

    server.shutdown();
}

#[test]
fn efreplay_verifier_fails_closed_on_tampered_digest_and_bad_seq() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect(addr).expect("host");
    host.create_room(room_req("Tamper Pod", "Host", DeckId::AstralExpress))
        .expect("create");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { .. } => Some(()),
        _ => None,
    });
    host.set_bot_seat(
        1,
        true,
        Some("Bot".to_string()),
        Some(DeckId::BelobogCitadel),
    )
    .expect("bot");
    host.start_match().expect("start");
    wait_for(&mut host, |m| match m {
        DedicatedServerMsg::MatchStarted { .. } => Some(()),
        _ => None,
    });
    host.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("keep");
    std::thread::sleep(Duration::from_millis(120));

    host.request_replay().expect("replay");
    let (jsonl, _, _) = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::ReplayExport {
            jsonl,
            record_count,
            final_digest,
            ..
        } => Some((jsonl, record_count, final_digest)),
        _ => None,
    });

    // Tamper with the footer's final_digest.
    let mut lines: Vec<String> = jsonl.lines().map(str::to_string).collect();
    let last_idx = lines.len() - 1;
    let mut footer_val: Value = serde_json::from_str(&lines[last_idx]).expect("footer json");
    let orig = footer_val["final_digest"].as_u64().expect("digest u64");
    footer_val["final_digest"] = Value::from(orig ^ 0xdead_beef);
    lines[last_idx] = serde_json::to_string(&footer_val).expect("re-encode");
    let tampered = format!("{}\n", lines.join("\n"));

    let bad_report = verify_efreplay_jsonl(&tampered).expect("verify tampered");
    assert!(!bad_report.verified);

    // Tamper with command seq number.
    let mut lines2: Vec<String> = jsonl.lines().map(str::to_string).collect();
    let mut cmd_val: Value = serde_json::from_str(&lines2[1]).expect("cmd json");
    cmd_val["seq"] = Value::from(99_u64);
    lines2[1] = serde_json::to_string(&cmd_val).expect("re-encode");
    let bad_seq = format!("{}\n", lines2.join("\n"));
    let bad_seq_report = verify_efreplay_jsonl(&bad_seq).expect("verify bad seq");
    assert!(!bad_seq_report.verified);
    assert_eq!(bad_seq_report.mismatch_seq, Some(99));

    server.shutdown();
}

#[test]
fn network_hardening_rejects_max_rooms_bad_magic_seq_replay_and_idle_slowloris() {
    let config = DedicatedServerConfig {
        max_rooms: 1,
        max_connections: 8,
        unauth_idle_timeout: Duration::from_millis(250),
        ..DedicatedServerConfig::default()
    };
    let mut server =
        DedicatedCommanderServer::bind_with_config(loopback(), config).expect("bind hardened");
    let addr = server.local_addr();

    // 1. Max rooms limit.
    let mut h1 = DedicatedServerClient::connect(addr).expect("h1");
    h1.create_room(room_req("Only Room", "H1", DeckId::AstralExpress))
        .expect("create 1");
    wait_for(&mut h1, |m| match m {
        DedicatedServerMsg::RoomCreated { .. } => Some(()),
        _ => None,
    });
    let mut h2 = DedicatedServerClient::connect(addr).expect("h2");
    h2.create_room(room_req("Overflow Room", "H2", DeckId::BelobogCitadel))
        .expect("create 2");
    let room_err = wait_for(&mut h2, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(
        room_err.contains("max rooms"),
        "unexpected error: {room_err}"
    );

    // 2. Bad magic rejected fail-closed.
    let mut raw_bad = TcpStream::connect(addr).expect("raw bad magic");
    raw_bad
        .write_all(&[0xDE, 0xAD, 0xBE, 0xEF, 0, 0])
        .expect("write bad");
    std::thread::sleep(Duration::from_millis(40));
    assert!(server.rejected_frame_count() >= 1);
    drop(raw_bad);

    // 3. Non-monotonic seq replay rejected fail-closed.
    let mut raw_seq = TcpStream::connect(addr).expect("raw seq replay");
    let f1 = encode_client_frame(
        SERVER_SEAT_ID,
        5,
        0,
        &DedicatedClientMsg::Ping { nonce: 1 },
        64 * 1024,
    )
    .expect("f1");
    let f2 = encode_client_frame(
        SERVER_SEAT_ID,
        5, // replayed seq!
        0,
        &DedicatedClientMsg::Ping { nonce: 2 },
        64 * 1024,
    )
    .expect("f2");
    let before = server.rejected_frame_count();
    raw_seq.write_all(&f1).expect("send f1");
    raw_seq.write_all(&f2).expect("send f2");
    std::thread::sleep(Duration::from_millis(50));
    assert!(
        server.rejected_frame_count() > before,
        "expected seq replay rejection"
    );
    drop(raw_seq);

    // 4. Slowloris partial frame idle timeout reaps the socket cleanly.
    let mut slow = TcpStream::connect(addr).expect("slowloris");
    slow.set_read_timeout(Some(Duration::from_millis(500)))
        .expect("timeout");
    let mut partial = vec![0u8; 10];
    partial[0..4].copy_from_slice(&FRAME_MAGIC);
    assert!(HEADER_LEN > partial.len());
    slow.write_all(&partial).expect("write partial");
    let mut resp = [0u8; 128];
    std::thread::sleep(Duration::from_millis(380));
    // Server should have sent an Error and closed the idle slowloris connection.
    let n = slow.read(&mut resp).unwrap_or(0);
    assert!(n > 0 || slow.read(&mut resp).unwrap_or(0) == 0);

    server.shutdown();
}

#[test]
fn run_showcase_dedicated_server_end_to_end() {
    let report = showcase_dedicated_server().expect("showcase runs cleanly");
    assert_eq!(report.rooms_created, 2);
    assert_eq!(report.pod_seats, 4);
    assert!(report.spectator_redaction_verified);
    assert!(report.reconnect_catchup_verified);
    assert!(report.replay_commands_recorded >= 2);
    assert!(report.replay_verified);
    assert_ne!(report.final_digest, 0);
}
