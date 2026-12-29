#![forbid(unsafe_code)]
//! Purple-team adversarial security & anti-cheat regression tests for `ef-commander-dedicated-server`.

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use ef_commander_dedicated_server::{
    CreateRoomRequest, DEFAULT_MAX_PAYLOAD_BYTES, DedicatedClientMsg, DedicatedCommanderServer,
    DedicatedServerClient, DedicatedServerConfig, DedicatedServerMsg, ReplayError, RoomId,
    RoomSeatView, encode_client_frame, encode_server_frame, room::RoomState, try_pop_client_frame,
    try_pop_server_frame, verify_efreplay_jsonl,
};
use ef_commander_live_session::{ClientCommand, DeckId};
use ef_commander_tcp_net::{
    CHANNEL_CONTROL, CHANNEL_SYNC, MAX_JSON_NESTING_DEPTH, SERVER_SEAT_ID, TcpNetError,
    encode_raw_frame,
};
use ef_format_ruleset_engine::{DecklistVisibility, FormatId, LobbyRulesetOverride};
use ef_mtg_deckbuilder::{DeckEntry, DeckList};

const TIMEOUT: Duration = Duration::from_secs(4);

fn loopback() -> SocketAddr {
    "127.0.0.1:0".parse().expect("loopback")
}

fn room_req(name: &str, creator: &str, password: Option<&str>) -> CreateRoomRequest {
    CreateRoomRequest {
        name: name.to_string(),
        format: FormatId::Commander,
        max_seats: 4,
        password: password.map(str::to_string),
        allow_spectators: true,
        chess_clock_secs: 0,
        creator_name: creator.to_string(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(0x5EED_CAFE),
    }
}

fn raw_connect(addr: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect_timeout(&addr, TIMEOUT).expect("tcp connect");
    stream
        .set_read_timeout(Some(Duration::from_millis(800)))
        .expect("read timeout");
    stream
        .set_write_timeout(Some(Duration::from_millis(800)))
        .expect("write timeout");
    stream.set_nodelay(true).expect("nodelay");
    stream
}

fn read_server_error(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Ok(Some(frame)) = try_pop_server_frame(&mut buf, DEFAULT_MAX_PAYLOAD_BYTES) {
            if let DedicatedServerMsg::Error { message } = frame.message {
                return Some(message);
            }
            continue;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(err)
                if err.kind() == ErrorKind::WouldBlock || err.kind() == ErrorKind::TimedOut =>
            {
                return None;
            }
            Err(_) => return None,
        }
    }
    None
}

fn wait_for<T>(
    client: &mut DedicatedServerClient,
    mut pred: impl FnMut(DedicatedServerMsg) -> Option<T>,
) -> T {
    let deadline = Instant::now() + TIMEOUT;
    while Instant::now() < deadline {
        if let Some(msg) = client.poll_event() {
            if let Some(v) = pred(msg) {
                return v;
            }
        } else {
            thread::sleep(Duration::from_millis(2));
        }
    }
    panic!("timed out waiting for DedicatedServerMsg");
}

#[test]
fn protocol_rejects_channel_smuggling_and_json_nesting_bombs() {
    let list_json = serde_json::to_vec(&DedicatedClientMsg::ListRooms).expect("serialize");
    let smuggled = encode_raw_frame(
        SERVER_SEAT_ID,
        CHANNEL_SYNC,
        1,
        0,
        &list_json,
        DEFAULT_MAX_PAYLOAD_BYTES,
    )
    .expect("encode");
    let mut buf = smuggled;
    assert!(matches!(
        try_pop_client_frame(&mut buf, DEFAULT_MAX_PAYLOAD_BYTES).unwrap_err(),
        TcpNetError::ChannelMismatch {
            expected: CHANNEL_CONTROL,
            got: CHANNEL_SYNC
        }
    ));

    let bomb = format!(
        "{}{}",
        "{".repeat(MAX_JSON_NESTING_DEPTH + 4),
        "}".repeat(MAX_JSON_NESTING_DEPTH + 4)
    );
    let bomb_frame = encode_raw_frame(
        SERVER_SEAT_ID,
        CHANNEL_CONTROL,
        1,
        0,
        bomb.as_bytes(),
        DEFAULT_MAX_PAYLOAD_BYTES,
    )
    .expect("encode bomb");
    let mut bomb_buf = bomb_frame;
    assert!(matches!(
        try_pop_client_frame(&mut bomb_buf, DEFAULT_MAX_PAYLOAD_BYTES).unwrap_err(),
        TcpNetError::JsonNestingTooDeep { .. }
    ));
}

#[test]
fn server_reaps_ping_listrooms_slowloris_bypass() {
    let cfg = DedicatedServerConfig {
        unauth_idle_timeout: Duration::from_millis(120),
        ..DedicatedServerConfig::default()
    };
    let mut server = DedicatedCommanderServer::bind_with_config(loopback(), cfg).expect("bind");
    let mut raw = raw_connect(server.local_addr());

    // Previously sending Ping/ListRooms permanently disabled unauth_idle_timeout.
    let ping = encode_client_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &DedicatedClientMsg::Ping { nonce: 42 },
        DEFAULT_MAX_PAYLOAD_BYTES,
    )
    .expect("ping");
    let list = encode_client_frame(
        SERVER_SEAT_ID,
        2,
        0,
        &DedicatedClientMsg::ListRooms,
        DEFAULT_MAX_PAYLOAD_BYTES,
    )
    .expect("list");
    raw.write_all(&ping).expect("write ping");
    raw.write_all(&list).expect("write list");

    thread::sleep(Duration::from_millis(300));
    let err = read_server_error(&mut raw).expect("idle connection must be timed out");
    assert!(err.contains("timed out"));
    server.shutdown();
}

#[test]
fn server_blocks_spectator_replay_oracle_and_header_seat_spoofing() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect_with_timeout(addr, TIMEOUT).expect("host");
    host.create_room(room_req("Oracle Pod", "Host", None))
        .expect("create");
    let room_id = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });

    host.set_bot_seat(
        1,
        true,
        Some("Bot1".to_string()),
        Some(DeckId::BelobogCitadel),
    )
    .expect("bot");

    let mut spec = DedicatedServerClient::connect_with_timeout(addr, TIMEOUT).expect("spec");
    spec.spectate_room(room_id.clone(), "Observer")
        .expect("spectate");
    wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::SpectatingRoom { .. } => Some(()),
        _ => None,
    });

    host.start_match().expect("start");
    let host_hand_ids: Vec<u64> = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::MatchStarted { snapshot, .. } => {
            Some(snapshot.viewer_hand.iter().map(|c| c.object_id.0).collect())
        }
        _ => None,
    });
    assert!(!host_hand_ids.is_empty());

    // Spectator snapshot must never expose any player's hidden hand object IDs.
    let spec_snap = wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::SpectatorMatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });
    for hid in &host_hand_ids {
        assert!(
            !spec_snap.public_object_ids.contains(hid),
            "spectator leaked hidden hand object id {hid}"
        );
    }

    // Spectator attempting mid-game RequestReplay MUST be denied to prevent seed/decklist oracle leak.
    spec.request_replay().expect("spec request replay");
    let err_msg = wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        DedicatedServerMsg::ReplayExport { .. } => {
            panic!("spectator must not receive mid-game replay")
        }
        _ => None,
    });
    assert!(err_msg.contains("spectators cannot export replays"));

    // Spectator cannot submit gameplay commands.
    spec.submit_command(ClientCommand::PassPriority)
        .expect("spec submit cmd");
    wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::CommandRejected { .. } => Some(()),
        _ => None,
    });

    // Unseated/lobby-browser client spoofing seat_id = 0 in EFNT header is rejected fail-closed.
    let mut raw = raw_connect(addr);
    let spoofed = encode_client_frame(
        0,
        1,
        0,
        &DedicatedClientMsg::ListRooms,
        DEFAULT_MAX_PAYLOAD_BYTES,
    )
    .expect("encode spoof");
    raw.write_all(&spoofed).expect("write spoof");
    let spoof_err = read_server_error(&mut raw).expect("spoof rejected");
    assert!(spoof_err.contains("0xFF"));

    host.disconnect();
    spec.disconnect();
    server.shutdown();
}

#[test]
fn server_enforces_password_strength_bounds_display_sanitization_and_spectator_cap() {
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect_with_timeout(addr, TIMEOUT).expect("host");

    // Control/BiDi characters in room name rejected.
    host.create_room(room_req("Bad\u{202E}Room", "Host", None))
        .expect("create bad room");
    let msg = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(msg.contains("forbidden"));

    // Oversized password (>128 bytes) rejected.
    let huge_pw = "p".repeat(129);
    host.create_room(room_req("Pw Room", "Host", Some(&huge_pw)))
        .expect("create huge pw");
    let pw_msg = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(pw_msg.contains("password"));

    // Valid password-protected room created.
    host.create_room(room_req("Vault Pod", "Host", Some("correct-horse")))
        .expect("create valid");
    let room_id = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, .. } => Some(room_id),
        _ => None,
    });

    // Wrong, empty, and oversized passwords all rejected.
    let mut guest = DedicatedServerClient::connect_with_timeout(addr, TIMEOUT).expect("guest");
    for attempt in [None, Some(""), Some("wrong"), Some(huge_pw.as_str())] {
        guest
            .join_room(
                room_id.clone(),
                "Guest",
                attempt.map(str::to_string),
                DeckId::BelobogCitadel,
                None,
            )
            .expect("join attempt");
        let err = wait_for(&mut guest, |m| match m {
            DedicatedServerMsg::Error { message } => Some(message),
            _ => None,
        });
        assert!(err.contains("password"));
    }

    // Valid password succeeds, then non-admin Rule-0/Kick/Swap/Bot/Start attempts all fail closed.
    guest
        .join_room(
            room_id.clone(),
            "Guest",
            Some("correct-horse".to_string()),
            DeckId::BelobogCitadel,
            None,
        )
        .expect("join valid");
    wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::JoinedRoom { seat: 1, .. } => Some(()),
        _ => None,
    });

    guest
        .update_rule0(LobbyRulesetOverride {
            starting_life_override: Some(999),
            free_commander_tax_override: Some(true),
            ..LobbyRulesetOverride::default()
        })
        .expect("non-admin rule0");
    wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::AdminActionRejected { .. } => Some(()),
        _ => None,
    });

    guest.kick_seat(0).expect("non-admin kick");
    wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::AdminActionRejected { .. } => Some(()),
        _ => None,
    });

    guest.swap_seats(0, 1).expect("non-admin swap");
    wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::AdminActionRejected { .. } => Some(()),
        _ => None,
    });

    guest.start_match().expect("non-admin start");
    wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::AdminActionRejected { .. } => Some(()),
        _ => None,
    });

    // Oversized reconnect token rejected fail-closed.
    {
        let mut raw = raw_connect(addr);
        let frame = encode_client_frame(
            0,
            1,
            0,
            &DedicatedClientMsg::ReconnectRoom {
                room_id: room_id.clone(),
                seat: 0,
                token: "0".repeat(200),
            },
            DEFAULT_MAX_PAYLOAD_BYTES,
        )
        .expect("encode");
        raw.write_all(&frame).expect("write");
        let err = read_server_error(&mut raw).expect("oversized token error");
        assert!(err.contains("invalid seat or reconnect token"));
    }

    // Spectator cap DoS defense: 32 succeed, 33rd is rejected.
    let mut specs = Vec::with_capacity(32);
    for idx in 0..32 {
        let mut s = DedicatedServerClient::connect_with_timeout(addr, TIMEOUT).expect("spec");
        s.spectate_room(room_id.clone(), format!("Spec{idx}"))
            .expect("spectate");
        wait_for(&mut s, |m| match m {
            DedicatedServerMsg::SpectatingRoom { .. } => Some(()),
            _ => None,
        });
        specs.push(s);
    }
    let mut extra = DedicatedServerClient::connect_with_timeout(addr, TIMEOUT).expect("extra");
    extra
        .spectate_room(room_id, "SpecOverflow")
        .expect("extra spectate");
    let cap_err = wait_for(&mut extra, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(cap_err.contains("spectator limit"));

    drop(specs);
    extra.disconnect();
    guest.disconnect();
    host.disconnect();
    server.shutdown();
}

#[test]
fn replay_verifier_rejects_line_flood_and_duplicate_or_unknown_seats() {
    let header_dup_seats = r#"{"record":"header","version":1,"room_id":"r1","room_name":"Test","format":"commander","seed":1,"seats":[{"seat":0,"display_name":"A","role":"human","deck":"astral_express"},{"seat":0,"display_name":"B","role":"bot","deck":"belobog_citadel"}],"rule0_override":{},"effective_ruleset_hash":0,"starting_life":40,"chess_clock_secs":0}
{"record":"footer","total_commands":0,"final_digest":0,"winner":null}
"#;
    assert!(matches!(
        verify_efreplay_jsonl(header_dup_seats).unwrap_err(),
        ReplayError::Structure(msg) if msg.contains("duplicate seat id")
    ));

    let header_bad_custom_deck = r#"{"record":"header","version":1,"room_id":"r1","room_name":"Test","format":"commander","seed":1,"seats":[{"seat":0,"display_name":"A","role":"human","deck":"astral_express"},{"seat":1,"display_name":"B","role":"bot","deck":"belobog_citadel"}],"rule0_override":{},"effective_ruleset_hash":0,"starting_life":40,"chess_clock_secs":0,"custom_decks":[[3,{"name":null,"commander":[],"deck":[],"sideboard":[],"companion":[]}]]}
{"record":"footer","total_commands":0,"final_digest":0,"winner":null}
"#;
    assert!(matches!(
        verify_efreplay_jsonl(header_bad_custom_deck).unwrap_err(),
        ReplayError::Structure(msg) if msg.contains("unknown seat")
    ));

    let line_flood = "\n".repeat(100_005);
    assert!(matches!(
        verify_efreplay_jsonl(&line_flood).unwrap_err(),
        ReplayError::Structure(msg) if msg.contains("maximum line limit")
    ));
}

#[test]
fn dedicated_client_fails_closed_on_replayed_server_seq() {
    let listener = TcpListener::bind(loopback()).expect("bind fake server");
    let addr = listener.local_addr().expect("addr");
    let server = thread::spawn(move || {
        let (mut sock, _) = listener.accept().expect("accept");
        let f1 = encode_server_frame(
            3,
            0,
            &DedicatedServerMsg::Pong { nonce: 1 },
            DEFAULT_MAX_PAYLOAD_BYTES,
        )
        .expect("f1");
        let f2 = encode_server_frame(
            2,
            0,
            &DedicatedServerMsg::Pong { nonce: 2 },
            DEFAULT_MAX_PAYLOAD_BYTES,
        )
        .expect("f2");
        sock.write_all(&f1).expect("write f1");
        sock.write_all(&f2).expect("write f2");
        thread::sleep(Duration::from_millis(100));
    });

    let mut client =
        DedicatedServerClient::connect_with_timeout(addr, TIMEOUT).expect("connect client");
    wait_for(&mut client, |m| match m {
        DedicatedServerMsg::Pong { nonce: 1 } => Some(()),
        _ => None,
    });
    let err = wait_for(&mut client, |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(err.contains("non-monotonic server sequence"));
    assert!(!RoomId::new("ok").as_str().is_empty());
    server.join().expect("join fake server");
}

fn secret_mono_u_custom_deck() -> DeckList {
    DeckList {
        name: Some("Secret Mono-U Vault 9042".to_string()),
        commander: vec![DeckEntry::new(1, "Urza, Lord High Artificer")],
        companion: Vec::new(),
        deck: vec![
            DeckEntry::new(1, "Sol Ring"),
            DeckEntry::new(1, "Counterspell"),
            DeckEntry::new(1, "Brainstorm"),
            DeckEntry::new(96, "Island"),
        ],
        sideboard: Vec::new(),
        maybeboard: Vec::new(),
    }
}

#[test]
fn purple_team_decklist_visibility_redacts_closed_validates_bans_and_exposes_open() {
    let custom_deck = secret_mono_u_custom_deck();
    let secret_tokens = [
        "Secret Mono-U Vault 9042",
        "Urza, Lord High Artificer",
        "Sol Ring",
        "Counterspell",
        "Brainstorm",
    ];

    // 1. Host-side Rust API always retains the validated DeckList even when Closed.
    let (mut unit_room, _tok) = RoomState::new(
        RoomId::new("unit-vis"),
        CreateRoomRequest {
            name: "Host Audit".to_string(),
            format: FormatId::Commander,
            max_seats: 2,
            password: None,
            allow_spectators: true,
            chess_clock_secs: 0,
            creator_name: "Host".to_string(),
            deck_id: DeckId::AstralExpress,
            submitted_deck: Some(custom_deck.clone()),
            seed: Some(101),
        },
        1,
        101,
    )
    .expect("create unit room");
    assert_eq!(
        unit_room.effective_ruleset.decklist_visibility,
        DecklistVisibility::Closed
    );
    let host_lists = unit_room.host_validated_decklists();
    assert_eq!(host_lists.len(), 1);
    assert_eq!(host_lists[0].0, 0);
    assert_eq!(host_lists[0].1, custom_deck);

    // Non-owner projection under Closed redacts decklist & name while keeping validation summary.
    let (vis_closed, peer_entries) = unit_room.seat_decklists_for_viewer(Some(1));
    assert_eq!(vis_closed, DecklistVisibility::Closed);
    let seat0_for_peer_json = serde_json::to_string(&peer_entries[0]).expect("serialize entry");
    assert!(peer_entries[0].deck_validated);
    assert_eq!(peer_entries[0].deck_card_count, 100);
    assert!(peer_entries[0].decklist_redacted);
    assert!(peer_entries[0].visible_decklist.is_none());
    assert!(peer_entries[0].custom_deck_name.is_none());
    assert!(!seat0_for_peer_json.contains("visible_decklist"));
    assert!(!seat0_for_peer_json.contains("custom_deck_name"));
    for tok in secret_tokens {
        assert!(
            !seat0_for_peer_json.contains(tok),
            "closed peer JSON leaked {tok}"
        );
    }

    // House-banning a card inside Seat 0's hidden deck invalidates it even while Closed.
    unit_room
        .update_rule0_override(
            0,
            LobbyRulesetOverride {
                house_banned_cards: ["Sol Ring".to_owned()].into_iter().collect(),
                ..LobbyRulesetOverride::default()
            },
        )
        .expect("house ban Sol Ring");
    let seat0_after_ban = &unit_room.lobby_snapshot_for_viewer(Some(1)).seats[0];
    assert!(!seat0_after_ban.deck_validated);
    assert!(seat0_after_ban.decklist_redacted);
    assert!(seat0_after_ban.custom_deck_name.is_none());

    // 2. End-to-end TCP wire proof across Host (Seat 0), Guest (Seat 1), and Spectator.
    let mut server = DedicatedCommanderServer::bind(loopback()).expect("bind");
    let addr = server.local_addr();

    let mut host = DedicatedServerClient::connect_with_timeout(addr, TIMEOUT).expect("host");
    let mut req = room_req("Closed Vault", "Host", None);
    req.submitted_deck = Some(custom_deck.clone());
    host.create_room(req).expect("create room");
    let (room_id, host_created_lobby) = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, lobby, .. } => Some((room_id, lobby)),
        _ => None,
    });
    assert_eq!(
        host_created_lobby.seats[0].custom_deck_name.as_deref(),
        Some("Secret Mono-U Vault 9042")
    );
    assert!(host_created_lobby.seats[0].deck_validated);
    assert_eq!(host_created_lobby.seats[0].deck_card_count, 100);
    assert!(!host_created_lobby.seats[0].decklist_redacted);

    let mut guest = DedicatedServerClient::connect_with_timeout(addr, TIMEOUT).expect("guest");
    guest
        .join_room(room_id.clone(), "Guest", None, DeckId::BelobogCitadel, None)
        .expect("guest join");
    let guest_joined_lobby = wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::JoinedRoom { lobby, .. } => Some(lobby),
        _ => None,
    });
    let guest_lobby_json = serde_json::to_string(&guest_joined_lobby).expect("guest lobby json");
    for tok in secret_tokens {
        assert!(
            !guest_lobby_json.contains(tok),
            "guest lobby JSON leaked {tok}"
        );
    }

    let mut spec = DedicatedServerClient::connect_with_timeout(addr, TIMEOUT).expect("spec");
    spec.spectate_room(room_id, "Observer").expect("spectate");
    let spec_lobby = wait_for(&mut spec, |m| match m {
        DedicatedServerMsg::SpectatingRoom { lobby, .. } => Some(lobby),
        _ => None,
    });
    let spec_lobby_json = serde_json::to_string(&spec_lobby).expect("spec lobby json");
    for tok in secret_tokens {
        assert!(
            !spec_lobby_json.contains(tok),
            "spectator lobby JSON leaked {tok}"
        );
    }

    // RequestSeatDecklists: owner sees full list; guest and spectator see zero card names.
    host.request_seat_decklists().expect("host req decklists");
    let host_decklists_msg = wait_for(&mut host, |m| match m {
        msg @ DedicatedServerMsg::SeatDecklists { .. } => Some(msg),
        _ => None,
    });
    match &host_decklists_msg {
        DedicatedServerMsg::SeatDecklists {
            visibility,
            entries,
        } => {
            assert_eq!(*visibility, DecklistVisibility::Closed);
            assert_eq!(entries[0].visible_decklist.as_ref(), Some(&custom_deck));
            assert!(!entries[0].decklist_redacted);
            assert!(entries[1].visible_decklist.is_none());
            assert!(entries[1].decklist_redacted);
        }
        _ => unreachable!(),
    }

    guest.request_seat_decklists().expect("guest req decklists");
    let guest_decklists_msg = wait_for(&mut guest, |m| match m {
        msg @ DedicatedServerMsg::SeatDecklists { .. } => Some(msg),
        _ => None,
    });
    let guest_decklists_json =
        serde_json::to_string(&guest_decklists_msg).expect("guest decklists json");
    for tok in secret_tokens {
        assert!(
            !guest_decklists_json.contains(tok),
            "guest SeatDecklists JSON leaked {tok}"
        );
    }
    match &guest_decklists_msg {
        DedicatedServerMsg::SeatDecklists {
            visibility,
            entries,
        } => {
            assert_eq!(*visibility, DecklistVisibility::Closed);
            assert!(entries[0].deck_validated);
            assert_eq!(entries[0].deck_card_count, 100);
            assert!(entries[0].decklist_redacted);
            assert!(entries[0].visible_decklist.is_none());
            assert!(entries[0].custom_deck_name.is_none());
            assert!(entries[1].visible_decklist.is_some());
            assert!(!entries[1].decklist_redacted);
        }
        _ => unreachable!(),
    }

    spec.request_seat_decklists().expect("spec req decklists");
    let spec_decklists_msg = wait_for(&mut spec, |m| match m {
        msg @ DedicatedServerMsg::SeatDecklists { .. } => Some(msg),
        _ => None,
    });
    let spec_decklists_json =
        serde_json::to_string(&spec_decklists_msg).expect("spec decklists json");
    for tok in secret_tokens {
        assert!(
            !spec_decklists_json.contains(tok),
            "spectator SeatDecklists JSON leaked {tok}"
        );
    }

    // Rule-0 custom banlist still rejects Seat 0's deck under Closed mode!
    host.update_rule0(LobbyRulesetOverride {
        house_banned_cards: ["Sol Ring".to_owned()].into_iter().collect(),
        ..LobbyRulesetOverride::default()
    })
    .expect("rule0 ban");
    let banned_lobby = wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::LobbyUpdated { lobby } => Some(lobby),
        _ => None,
    });
    assert!(!banned_lobby.seats[0].deck_validated);
    assert!(banned_lobby.seats[0].decklist_redacted);
    host.start_match().expect("start rejected");
    let start_rej = wait_for(&mut host, |m| match m {
        DedicatedServerMsg::AdminActionRejected { reason } => Some(reason),
        _ => None,
    });
    assert!(start_rej.contains("deck rejected"));

    // Toggle Rule-0 to Open (clearing the house ban): full validated decklists now exposed.
    host.update_rule0(LobbyRulesetOverride {
        decklist_visibility: Some(DecklistVisibility::Open),
        ..LobbyRulesetOverride::default()
    })
    .expect("rule0 open");
    let open_lobby = wait_for(&mut guest, |m| match m {
        DedicatedServerMsg::LobbyUpdated { lobby }
            if lobby.effective_ruleset.decklist_visibility == DecklistVisibility::Open =>
        {
            Some(lobby)
        }
        _ => None,
    });
    assert!(open_lobby.seats[0].deck_validated);
    assert!(!open_lobby.seats[0].decklist_redacted);
    assert_eq!(
        open_lobby.seats[0].custom_deck_name.as_deref(),
        Some("Secret Mono-U Vault 9042")
    );

    guest.request_seat_decklists().expect("guest open lists");
    let guest_open_msg = wait_for(&mut guest, |m| match m {
        msg @ DedicatedServerMsg::SeatDecklists {
            visibility: DecklistVisibility::Open,
            ..
        } => Some(msg),
        _ => None,
    });
    match guest_open_msg {
        DedicatedServerMsg::SeatDecklists {
            visibility,
            entries,
        } => {
            assert_eq!(visibility, DecklistVisibility::Open);
            assert_eq!(entries[0].visible_decklist.as_ref(), Some(&custom_deck));
            assert!(!entries[0].decklist_redacted);
            assert!(entries[1].visible_decklist.is_some());
        }
        _ => unreachable!(),
    }

    spec.request_seat_decklists().expect("spec open lists");
    let spec_open_msg = wait_for(&mut spec, |m| match m {
        msg @ DedicatedServerMsg::SeatDecklists {
            visibility: DecklistVisibility::Open,
            ..
        } => Some(msg),
        _ => None,
    });
    match spec_open_msg {
        DedicatedServerMsg::SeatDecklists { entries, .. } => {
            assert_eq!(entries[0].visible_decklist.as_ref(), Some(&custom_deck));
            assert!(!entries[0].decklist_redacted);
        }
        _ => unreachable!(),
    }

    // Backwards-compatibility: missing decklist_redacted defaults to true (fail-closed).
    let legacy_seat: RoomSeatView = serde_json::from_str(
        r#"{"seat":0,"player_name":"A","deck_id":"astral_express","is_bot":false,"connected":true,"ready":false,"is_admin":true,"remaining_clock_ms":0,"auto_yield":"none"}"#,
    )
    .expect("legacy RoomSeatView");
    assert!(legacy_seat.decklist_redacted);
    assert!(!legacy_seat.deck_validated);
    assert_eq!(legacy_seat.deck_card_count, 0);

    spec.disconnect();
    guest.disconnect();
    host.disconnect();
    server.shutdown();
}
