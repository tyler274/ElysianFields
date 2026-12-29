#![forbid(unsafe_code)]

//! Live localhost loopback (`127.0.0.1:0`) multi-client multiplayer E2E tests
//! spanning native EFNT TCP and RFC 6455 WebSocket clients through
//! `WsMultiplayerGateway` and `DedicatedCommanderServer`.

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use ef_commander_dedicated_server::{
    CreateRoomRequest, DedicatedClientMsg, DedicatedCommanderServer, DedicatedServerClient,
    DedicatedServerMsg, RoomId, SeatDecklistView,
};
use ef_commander_live_session::{ClientCommand, DeckId, RedactedTableSnapshot, SessionPhase};
use ef_format_ruleset_engine::{DecklistVisibility, FormatId};
use ef_ws_multiplayer_gateway::{
    MAX_WS_FRAME_BYTES, WS_CLOSE_NORMAL, WsFrame, WsGatewayConfig, WsMultiplayerGateway, WsOpcode,
    encode_close_payload, try_pop_ws_frame, write_ws_frame,
};

const TEST_TIMEOUT: Duration = Duration::from_secs(6);
const RFC_SAMPLE_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const CLIENT_MASK: [u8; 4] = [0x37, 0xFA, 0x21, 0x3D];

fn localhost_ephemeral() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

struct LoopbackWsClient {
    stream: TcpStream,
    buf: Vec<u8>,
}

impl LoopbackWsClient {
    fn connect(addr: SocketAddr) -> Self {
        let mut stream = TcpStream::connect_timeout(&addr, TEST_TIMEOUT).expect("connect ws");
        let _ = stream.set_nodelay(true);
        stream
            .set_read_timeout(Some(TEST_TIMEOUT))
            .expect("set read timeout");
        stream
            .set_write_timeout(Some(TEST_TIMEOUT))
            .expect("set write timeout");

        let req = format!(
            "GET /ws HTTP/1.1\r\n\
             Host: {addr}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: {RFC_SAMPLE_KEY}\r\n\
             Sec-WebSocket-Version: 13\r\n\
             \r\n"
        );
        stream.write_all(req.as_bytes()).expect("send ws upgrade");
        stream.flush().expect("flush ws upgrade");

        let mut buf = Vec::new();
        let mut tmp = [0u8; 2048];
        let head_end = loop {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
            let n = stream.read(&mut tmp).expect("read ws handshake");
            assert!(n > 0, "eof during ws handshake");
            buf.extend_from_slice(&tmp[..n]);
        };
        let head = std::str::from_utf8(&buf[..head_end]).expect("utf-8 handshake");
        assert!(
            head.starts_with("HTTP/1.1 101 Switching Protocols"),
            "unexpected handshake response: {head}"
        );
        let _ = buf.drain(..head_end);

        Self { stream, buf }
    }

    fn send_client_msg(&mut self, msg: &DedicatedClientMsg) {
        let json = serde_json::to_string(msg).expect("serialize client msg");
        write_ws_frame(
            &mut self.stream,
            WsOpcode::Text,
            json.as_bytes(),
            Some(CLIENT_MASK),
        )
        .expect("send ws frame");
    }

    fn recv_frame(&mut self) -> WsFrame {
        let deadline = Instant::now() + TEST_TIMEOUT;
        let mut tmp = [0u8; 4096];
        loop {
            if let Some(frame) =
                try_pop_ws_frame(&mut self.buf, false, MAX_WS_FRAME_BYTES).expect("decode ws frame")
            {
                return frame;
            }
            assert!(Instant::now() < deadline, "timed out waiting for ws frame");
            let n = self.stream.read(&mut tmp).expect("read ws bytes");
            assert!(n > 0, "unexpected eof waiting for ws frame");
            self.buf.extend_from_slice(&tmp[..n]);
        }
    }

    fn recv_msg(&mut self) -> DedicatedServerMsg {
        loop {
            let frame = self.recv_frame();
            match frame.opcode {
                WsOpcode::Text => {
                    return serde_json::from_slice(&frame.payload)
                        .expect("deserialize DedicatedServerMsg");
                }
                WsOpcode::Ping => {
                    let _ = write_ws_frame(
                        &mut self.stream,
                        WsOpcode::Pong,
                        &frame.payload,
                        Some(CLIENT_MASK),
                    );
                }
                other => panic!("unexpected ws opcode: {other:?}"),
            }
        }
    }

    fn wait_for<F, T>(&mut self, mut pred: F) -> T
    where
        F: FnMut(DedicatedServerMsg) -> Option<T>,
    {
        let deadline = Instant::now() + TEST_TIMEOUT;
        while Instant::now() < deadline {
            let msg = self.recv_msg();
            if let Some(out) = pred(msg) {
                return out;
            }
        }
        panic!("timed out waiting for matching DedicatedServerMsg over ws");
    }

    fn drain_latest_snapshot(&mut self) -> Option<RedactedTableSnapshot> {
        self.stream
            .set_read_timeout(Some(Duration::from_millis(80)))
            .expect("set short read timeout");
        let mut latest = None;
        let mut tmp = [0u8; 4096];
        loop {
            while let Some(frame) = try_pop_ws_frame(&mut self.buf, false, MAX_WS_FRAME_BYTES)
                .expect("decode buffered ws frame")
            {
                if frame.opcode == WsOpcode::Text {
                    let msg: DedicatedServerMsg = serde_json::from_slice(&frame.payload)
                        .expect("deserialize drained server msg");
                    if let DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                    | DedicatedServerMsg::MatchStarted { snapshot, .. } = msg
                    {
                        latest = Some(snapshot);
                    }
                }
            }
            match self.stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => self.buf.extend_from_slice(&tmp[..n]),
                Err(err)
                    if err.kind() == std::io::ErrorKind::WouldBlock
                        || err.kind() == std::io::ErrorKind::TimedOut =>
                {
                    break;
                }
                Err(err) => panic!("drain ws read error: {err}"),
            }
        }
        self.stream
            .set_read_timeout(Some(TEST_TIMEOUT))
            .expect("restore read timeout");
        latest
    }

    fn close(mut self) {
        let payload = encode_close_payload(WS_CLOSE_NORMAL, "bye");
        let _ = write_ws_frame(
            &mut self.stream,
            WsOpcode::Close,
            &payload,
            Some(CLIENT_MASK),
        );
    }
}

fn wait_for_tcp<F, T>(client: &mut DedicatedServerClient, mut pred: F) -> T
where
    F: FnMut(DedicatedServerMsg) -> Option<T>,
{
    let deadline = Instant::now() + TEST_TIMEOUT;
    while Instant::now() < deadline {
        if let Some(msg) = client.recv_timeout(Duration::from_millis(50))
            && let Some(out) = pred(msg)
        {
            return out;
        }
    }
    panic!("timed out waiting for matching DedicatedServerMsg over tcp");
}

fn drain_tcp_latest_snapshot(client: &mut DedicatedServerClient) -> Option<RedactedTableSnapshot> {
    let mut latest = None;
    while let Some(msg) = client.recv_timeout(Duration::from_millis(80)) {
        if let DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
        | DedicatedServerMsg::MatchStarted { snapshot, .. } = msg
        {
            latest = Some(snapshot);
        }
    }
    latest
}

fn assert_closed_decklists_redacted(viewer_seat: u8, entries: &[SeatDecklistView]) {
    assert_eq!(entries.len(), 4, "expected 4 seat decklist entries");
    for entry in entries {
        if entry.seat == viewer_seat {
            assert!(
                !entry.decklist_redacted,
                "viewer seat {viewer_seat} should see its own decklist"
            );
            assert!(
                entry.visible_decklist.is_some(),
                "viewer seat {viewer_seat} should receive its own visible_decklist"
            );
        } else {
            assert!(
                entry.decklist_redacted,
                "viewer seat {viewer_seat} must not inspect seat {}",
                entry.seat
            );
            assert!(
                entry.custom_deck_name.is_none(),
                "viewer seat {viewer_seat} leaked custom_deck_name for seat {}",
                entry.seat
            );
            assert!(
                entry.visible_decklist.is_none(),
                "viewer seat {viewer_seat} leaked visible_decklist for seat {}",
                entry.seat
            );
        }
    }
}

fn hand_ids(snapshot: &RedactedTableSnapshot) -> BTreeSet<u64> {
    snapshot
        .viewer_hand
        .iter()
        .map(|card| card.object_id.0)
        .collect()
}

fn assert_hands_disjoint_and_private(snapshots: &[RedactedTableSnapshot; 4]) {
    let hands: Vec<BTreeSet<u64>> = snapshots.iter().map(hand_ids).collect();
    for (seat, hand) in hands.iter().enumerate() {
        assert!(
            !hand.is_empty(),
            "seat {seat} opening hand must be non-empty"
        );
    }

    for i in 0..4 {
        for j in (i + 1)..4 {
            let overlap: BTreeSet<u64> = hands[i].intersection(&hands[j]).copied().collect();
            assert!(
                overlap.is_empty(),
                "seat {i} and seat {j} share private hand object ids: {overlap:?}"
            );
        }
    }

    // Verify no seat's private hand object IDs leak into public zones of any snapshot.
    for (viewer_idx, snap) in snapshots.iter().enumerate() {
        let mut public_ids = BTreeSet::new();
        for card in &snap.exile_zone {
            public_ids.insert(card.object_id.0);
        }
        for seat_view in &snap.seats {
            for card in seat_view
                .battlefield
                .iter()
                .chain(seat_view.graveyard.iter())
                .chain(seat_view.command_zone.iter())
            {
                public_ids.insert(card.object_id.0);
            }
        }
        for (owner_idx, owner_hand) in hands.iter().enumerate() {
            let leaked: BTreeSet<u64> = owner_hand.intersection(&public_ids).copied().collect();
            assert!(
                leaked.is_empty(),
                "viewer {viewer_idx} public zones leaked seat {owner_idx} hand ids: {leaked:?}"
            );
        }
    }
}

fn seat_index_of_priority(snap: &RedactedTableSnapshot) -> Option<usize> {
    let target = snap.priority_player?;
    snap.seats.iter().position(|s| s.player == target)
}

#[test]
fn four_seat_mixed_tcp_and_ws_loopback_enforces_privacy_priority_and_reconnect() {
    let mut server =
        DedicatedCommanderServer::bind(localhost_ephemeral()).expect("bind dedicated server");
    let gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(
        localhost_ephemeral(),
        server.local_addr(),
    ))
    .expect("bind ws gateway");

    // Seat 0: native EFNT TCP host.
    let mut seat0 = DedicatedServerClient::connect(server.local_addr()).expect("connect seat 0");
    seat0
        .create_room(CreateRoomRequest {
            name: "G146 Loopback Pod".to_owned(),
            format: FormatId::Commander,
            max_seats: 4,
            password: None,
            allow_spectators: false,
            chess_clock_secs: 0,
            creator_name: "HostSeat0".to_owned(),
            deck_id: DeckId::AstralExpress,
            submitted_deck: None,
            seed: Some(2026146),
        })
        .expect("create room");

    let (room_id, seat0_token): (RoomId, String) = wait_for_tcp(&mut seat0, |msg| match msg {
        DedicatedServerMsg::RoomCreated {
            room_id,
            seat: 0,
            reconnect_token,
            ..
        } => Some((room_id, reconnect_token)),
        _ => None,
    });

    // Seats 1, 2, 3: live RFC 6455 WebSocket clients through WsMultiplayerGateway.
    let decks = [
        DeckId::BelobogCitadel,
        DeckId::XianzhouLuofu,
        DeckId::PenaconyReverie,
    ];
    let mut ws_clients = Vec::with_capacity(3);
    let mut tokens = vec![seat0_token];

    for (idx, deck_id) in decks.into_iter().enumerate() {
        let expected_seat = (idx + 1) as u8;
        let mut ws = LoopbackWsClient::connect(gw.local_addr());
        ws.send_client_msg(&DedicatedClientMsg::JoinRoom {
            room_id: room_id.clone(),
            player_name: format!("WsSeat{expected_seat}"),
            password: None,
            deck_id,
            submitted_deck: None,
        });
        let tok = ws.wait_for(|msg| match msg {
            DedicatedServerMsg::JoinedRoom {
                room_id: r,
                seat,
                reconnect_token,
                ..
            } if r == room_id && seat == expected_seat => Some(reconnect_token),
            _ => None,
        });
        tokens.push(tok);
        ws_clients.push(ws);
    }

    // Verify Closed decklist visibility over live wire frames for every seat.
    seat0.request_seat_decklists().expect("seat 0 decklists");
    let (vis0, entries0) = wait_for_tcp(&mut seat0, |msg| match msg {
        DedicatedServerMsg::SeatDecklists {
            visibility,
            entries,
        } => Some((visibility, entries)),
        _ => None,
    });
    assert_eq!(vis0, DecklistVisibility::Closed);
    assert_closed_decklists_redacted(0, &entries0);

    for (idx, ws) in ws_clients.iter_mut().enumerate() {
        let seat = (idx + 1) as u8;
        ws.send_client_msg(&DedicatedClientMsg::RequestSeatDecklists);
        let (vis, entries) = ws.wait_for(|msg| match msg {
            DedicatedServerMsg::SeatDecklists {
                visibility,
                entries,
            } => Some((visibility, entries)),
            _ => None,
        });
        assert_eq!(vis, DecklistVisibility::Closed);
        assert_closed_decklists_redacted(seat, &entries);
    }

    // Ready up all 4 seats, disable auto-pass so priority advances manually per seat,
    // and start the match.
    seat0
        .set_auto_pass_no_moves(false)
        .expect("seat 0 manual priority");
    seat0.set_ready(true).expect("seat 0 ready");
    for ws in &mut ws_clients {
        ws.send_client_msg(&DedicatedClientMsg::SetAutoPassNoMoves { enabled: false });
        ws.send_client_msg(&DedicatedClientMsg::SetReady { ready: true });
    }
    let all_ready = wait_for_tcp(&mut seat0, |msg| match msg {
        DedicatedServerMsg::LobbyUpdated { lobby } => {
            (lobby.seats.len() == 4 && lobby.seats.iter().all(|s| s.ready)).then_some(true)
        }
        _ => None,
    });
    assert!(all_ready);

    seat0.start_match().expect("start match");

    let snap0 = wait_for_tcp(&mut seat0, |msg| match msg {
        DedicatedServerMsg::MatchStarted {
            seat: 0, snapshot, ..
        } => Some(snapshot),
        _ => None,
    });
    let snap1 = ws_clients[0].wait_for(|msg| match msg {
        DedicatedServerMsg::MatchStarted {
            seat: 1, snapshot, ..
        } => Some(snapshot),
        _ => None,
    });
    let snap2 = ws_clients[1].wait_for(|msg| match msg {
        DedicatedServerMsg::MatchStarted {
            seat: 2, snapshot, ..
        } => Some(snapshot),
        _ => None,
    });
    let snap3 = ws_clients[2].wait_for(|msg| match msg {
        DedicatedServerMsg::MatchStarted {
            seat: 3, snapshot, ..
        } => Some(snapshot),
        _ => None,
    });

    let mut latest = [snap0, snap1, snap2, snap3];
    assert_hands_disjoint_and_private(&latest);
    let seat1_original_hand = hand_ids(&latest[1]);

    // If the match starts in London Mulligan, keep opening hands on all 4 seats.
    if latest[0].session_phase == SessionPhase::Mulligan {
        seat0
            .submit_command(ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            })
            .expect("seat 0 keep hand");
        for ws in &mut ws_clients {
            ws.send_client_msg(&DedicatedClientMsg::SubmitCommand {
                command: ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            });
        }
        latest[0] = wait_for_tcp(&mut seat0, |msg| match msg {
            DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                if snapshot.session_phase == SessionPhase::ActiveGame =>
            {
                Some(snapshot)
            }
            _ => None,
        });
        for (idx, ws) in ws_clients.iter_mut().enumerate() {
            latest[idx + 1] = ws.wait_for(|msg| match msg {
                DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                    if snapshot.session_phase == SessionPhase::ActiveGame =>
                {
                    Some(snapshot)
                }
                _ => None,
            });
        }
        assert_hands_disjoint_and_private(&latest);
    }

    // Drive live manual priority passes across connected seats and confirm priority moves.
    let mut visited_priority_seats = BTreeSet::new();
    let initial_priority_seat =
        seat_index_of_priority(&latest[0]).expect("active game has a priority holder");
    visited_priority_seats.insert(initial_priority_seat);

    for _ in 0..4 {
        let holder =
            seat_index_of_priority(&latest[0]).expect("priority holder exists during active game");
        let prev_priority = latest[0].priority_player;
        let prev_phase = latest[0].phase;
        let prev_turn = latest[0].turn_number;

        if holder == 0 {
            seat0
                .submit_command(ClientCommand::PassPriority)
                .expect("seat 0 pass priority");
        } else {
            ws_clients[holder - 1].send_client_msg(&DedicatedClientMsg::SubmitCommand {
                command: ClientCommand::PassPriority,
            });
        }

        let updated0 = wait_for_tcp(&mut seat0, |msg| match msg {
            DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                if snapshot.priority_player != prev_priority
                    || snapshot.phase != prev_phase
                    || snapshot.turn_number != prev_turn =>
            {
                Some(snapshot)
            }
            _ => None,
        });
        if let Some(next_holder) = seat_index_of_priority(&updated0) {
            visited_priority_seats.insert(next_holder);
        }
        latest[0] = updated0;
    }
    assert!(
        visited_priority_seats.len() >= 2,
        "priority should traverse multiple live seats, saw {visited_priority_seats:?}"
    );

    // Sync WS snapshots after priority passes and verify privacy remains intact.
    if let Some(s0) = drain_tcp_latest_snapshot(&mut seat0) {
        latest[0] = s0;
    }
    for (idx, ws) in ws_clients.iter_mut().enumerate() {
        if let Some(s) = ws.drain_latest_snapshot() {
            latest[idx + 1] = s;
        }
    }
    assert_hands_disjoint_and_private(&latest);

    // Disconnect seat 1's WebSocket client.
    let old_ws1 = ws_clients.remove(0);
    old_ws1.close();
    std::thread::sleep(Duration::from_millis(80));

    // Wrong-seat and forged reconnect tokens MUST fail closed (each rejected
    // attempt receives an Error and is disconnected by the server).
    let mut wrong_seat_attacker = LoopbackWsClient::connect(gw.local_addr());
    wrong_seat_attacker.send_client_msg(&DedicatedClientMsg::ReconnectRoom {
        room_id: room_id.clone(),
        seat: 1,
        token: tokens[2].clone(),
    });
    let wrong_seat_err = wrong_seat_attacker.wait_for(|msg| match msg {
        DedicatedServerMsg::Error { message } => Some(message),
        DedicatedServerMsg::ReconnectedRoom { .. } => {
            panic!("wrong-seat token must never reclaim seat 1")
        }
        _ => None,
    });
    assert!(!wrong_seat_err.is_empty());
    assert_eq!(wrong_seat_attacker.recv_frame().opcode, WsOpcode::Close);
    wrong_seat_attacker.close();

    let mut forged_attacker = LoopbackWsClient::connect(gw.local_addr());
    forged_attacker.send_client_msg(&DedicatedClientMsg::ReconnectRoom {
        room_id: room_id.clone(),
        seat: 1,
        token: "forged-token-000000".to_owned(),
    });
    let forged_err = forged_attacker.wait_for(|msg| match msg {
        DedicatedServerMsg::Error { message } => Some(message),
        DedicatedServerMsg::ReconnectedRoom { .. } => {
            panic!("forged token must never reclaim seat 1")
        }
        _ => None,
    });
    assert!(!forged_err.is_empty());
    assert_eq!(forged_attacker.recv_frame().opcode, WsOpcode::Close);
    forged_attacker.close();

    // Valid reconnect restores seat 1 cleanly with zero foreign hand leaks.
    let mut restored_ws1 = LoopbackWsClient::connect(gw.local_addr());
    restored_ws1.send_client_msg(&DedicatedClientMsg::ReconnectRoom {
        room_id: room_id.clone(),
        seat: 1,
        token: tokens[1].clone(),
    });
    let reconnected_snap = restored_ws1.wait_for(|msg| match msg {
        DedicatedServerMsg::ReconnectedRoom {
            room_id: r,
            seat: 1,
            match_started: true,
            snapshot: Some(snap),
            ..
        } if r == room_id => Some(snap),
        DedicatedServerMsg::Error { message } => {
            panic!("valid seat 1 reconnect failed unexpectedly: {message}")
        }
        _ => None,
    });
    assert_eq!(hand_ids(&reconnected_snap), seat1_original_hand);
    latest[1] = reconnected_snap;
    assert_hands_disjoint_and_private(&latest);

    restored_ws1.close();
    for ws in ws_clients {
        ws.close();
    }
    seat0.disconnect();
    server.shutdown();
}
