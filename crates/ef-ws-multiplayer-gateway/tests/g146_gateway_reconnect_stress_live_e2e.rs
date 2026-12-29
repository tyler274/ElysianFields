#![forbid(unsafe_code)]
//! Live-binary reconnect stress and malformed-frame isolation E2E test for
//! `ef-ws-multiplayer-gateway`:
//! - Spawns real `CARGO_BIN_EXE_ef-ws-multiplayer-gateway` on `127.0.0.1:<ephemeral>`
//!   with a temporary `EF_WEB_ROOT`.
//! - Connects 4 live RFC 6455 WebSocket clients into a 4p Commander pod (`Closed` decklists).
//! - Fires invalid-UTF-8, control-byte/malformed-JSON, oversized, and unmasked frames from
//!   separate attacker connections while confirming healthy seats stay connected and isolated.
//! - Executes repeated mid-game disconnect/reconnect cycles across multiple seats confirming
//!   monotonic `seq`/`last_seq`, closed-decklist privacy, pairwise-disjoint hand isolation,
//!   forged/wrong-seat rejection, and clean binary shutdown + port release.

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ef_commander_dedicated_server::{
    CreateRoomRequest, DedicatedClientMsg, DedicatedServerMsg, RoomId, SeatDecklistView,
};
use ef_commander_live_session::{ClientCommand, DeckId, RedactedTableSnapshot, SessionPhase};
use ef_format_ruleset_engine::FormatId;
use ef_ws_multiplayer_gateway::{
    MAX_WS_FRAME_BYTES, WS_CLOSE_MESSAGE_TOO_BIG, WS_CLOSE_NORMAL, WS_CLOSE_PROTOCOL_ERROR,
    WsFrame, WsOpcode, encode_close_payload, try_pop_ws_frame, write_ws_frame,
};

const TEST_TIMEOUT: Duration = Duration::from_secs(8);
const RFC_SAMPLE_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const CLIENT_MASK: [u8; 4] = [0x29, 0x73, 0x84, 0x1D];

static TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);

struct BinaryGuard {
    child: Child,
    web_root: PathBuf,
}

impl BinaryGuard {
    fn shutdown(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.web_root);
    }
}

impl Drop for BinaryGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.web_root);
    }
}

fn pick_ephemeral_port() -> u16 {
    let listener = TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .expect("bind ephemeral port");
    listener.local_addr().expect("local addr").port()
}

fn http_get(addr: SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect_timeout(&addr, TEST_TIMEOUT).expect("connect http");
    stream
        .set_read_timeout(Some(TEST_TIMEOUT))
        .expect("read timeout");
    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).expect("write http get");
    stream.flush().expect("flush http get");
    let mut out = String::new();
    let _ = stream.read_to_string(&mut out);
    out
}

fn close_code_from_frame(frame: &WsFrame) -> Option<u16> {
    if frame.opcode != WsOpcode::Close || frame.payload.len() < 2 {
        return None;
    }
    Some(u16::from_be_bytes([frame.payload[0], frame.payload[1]]))
}

struct WsClient {
    stream: TcpStream,
    buf: Vec<u8>,
}

impl WsClient {
    fn connect(addr: SocketAddr, origin: Option<&str>) -> Self {
        let mut stream = TcpStream::connect_timeout(&addr, TEST_TIMEOUT).expect("connect ws");
        let _ = stream.set_nodelay(true);
        stream
            .set_read_timeout(Some(TEST_TIMEOUT))
            .expect("read timeout");
        stream
            .set_write_timeout(Some(TEST_TIMEOUT))
            .expect("write timeout");

        let origin_line = origin
            .map(|value| format!("Origin: {value}\r\n"))
            .unwrap_or_default();
        let req = format!(
            "GET /ws HTTP/1.1\r\n\
             Host: {addr}\r\n\
             {origin_line}\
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
            "unexpected ws handshake: {head}"
        );
        let _ = buf.drain(..head_end);
        Self { stream, buf }
    }

    fn send(&mut self, msg: &DedicatedClientMsg) {
        let json = serde_json::to_string(msg).expect("serialize DedicatedClientMsg");
        write_ws_frame(
            &mut self.stream,
            WsOpcode::Text,
            json.as_bytes(),
            Some(CLIENT_MASK),
        )
        .expect("write ws text frame");
    }

    fn send_raw_text(&mut self, payload: &[u8]) {
        write_ws_frame(&mut self.stream, WsOpcode::Text, payload, Some(CLIENT_MASK))
            .expect("write raw text frame");
    }

    fn recv_frame(&mut self) -> Option<WsFrame> {
        let deadline = Instant::now() + TEST_TIMEOUT;
        let mut tmp = [0u8; 4096];
        loop {
            if let Some(frame) =
                try_pop_ws_frame(&mut self.buf, false, MAX_WS_FRAME_BYTES).expect("decode ws frame")
            {
                return Some(frame);
            }
            if Instant::now() >= deadline {
                return None;
            }
            match self.stream.read(&mut tmp) {
                Ok(0) => return None,
                Ok(n) => self.buf.extend_from_slice(&tmp[..n]),
                Err(_) => return None,
            }
        }
    }

    fn recv_msg(&mut self) -> Option<DedicatedServerMsg> {
        loop {
            let frame = self.recv_frame()?;
            match frame.opcode {
                WsOpcode::Text => {
                    return serde_json::from_slice(&frame.payload).ok();
                }
                WsOpcode::Ping => {
                    let _ = write_ws_frame(
                        &mut self.stream,
                        WsOpcode::Pong,
                        &frame.payload,
                        Some(CLIENT_MASK),
                    );
                }
                WsOpcode::Close => return None,
                _ => {}
            }
        }
    }

    fn wait_for<F, T>(&mut self, label: &str, mut pred: F) -> T
    where
        F: FnMut(DedicatedServerMsg) -> Option<T>,
    {
        let deadline = Instant::now() + TEST_TIMEOUT;
        let mut seen = Vec::new();
        while Instant::now() < deadline {
            if let Some(msg) = self.recv_msg() {
                seen.push(format!("{msg:?}"));
                if let Some(val) = pred(msg) {
                    return val;
                }
            }
        }
        panic!("timed out waiting for {label}; saw {seen:?}");
    }

    fn drain_latest_snapshot(&mut self) -> Option<(u64, RedactedTableSnapshot)> {
        self.stream
            .set_read_timeout(Some(Duration::from_millis(80)))
            .expect("set short read timeout");
        let mut latest = None;
        let mut tmp = [0u8; 4096];
        loop {
            while let Some(frame) = try_pop_ws_frame(&mut self.buf, false, MAX_WS_FRAME_BYTES)
                .expect("decode buffered ws frame")
            {
                if frame.opcode == WsOpcode::Text
                    && let Ok(msg) = serde_json::from_slice::<DedicatedServerMsg>(&frame.payload)
                    && let DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } = msg
                {
                    latest = Some((seq, snapshot));
                }
            }
            match self.stream.read(&mut tmp) {
                Ok(0) | Err(_) => break,
                Ok(n) => self.buf.extend_from_slice(&tmp[..n]),
            }
        }
        self.stream
            .set_read_timeout(Some(TEST_TIMEOUT))
            .expect("restore read timeout");
        latest
    }

    fn close(mut self) {
        let payload = encode_close_payload(WS_CLOSE_NORMAL, "done");
        let _ = write_ws_frame(
            &mut self.stream,
            WsOpcode::Close,
            &payload,
            Some(CLIENT_MASK),
        );
    }
}

fn hand_ids(snapshot: &RedactedTableSnapshot) -> BTreeSet<u64> {
    snapshot
        .viewer_hand
        .iter()
        .map(|card| card.object_id.0)
        .collect()
}

fn assert_decklists_redacted(viewer: u8, entries: &[SeatDecklistView]) {
    assert_eq!(entries.len(), 4);
    for entry in entries {
        if entry.seat == viewer {
            assert!(!entry.decklist_redacted);
            assert!(entry.visible_decklist.is_some());
        } else {
            assert!(entry.decklist_redacted);
            assert!(entry.custom_deck_name.is_none());
            assert!(entry.visible_decklist.is_none());
        }
    }
}

fn assert_hands_disjoint_and_private(snapshots: &[RedactedTableSnapshot; 4]) {
    let hands: Vec<BTreeSet<u64>> = snapshots.iter().map(hand_ids).collect();
    for (seat, hand) in hands.iter().enumerate() {
        assert!(!hand.is_empty(), "seat {seat} hand must be non-empty");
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
fn gateway_live_binary_reconnect_stress_and_malformed_frame_isolation() {
    let seq_id = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let web_root = std::env::temp_dir().join(format!(
        "ef_g146_rc_stress_{}_{}",
        std::process::id(),
        seq_id
    ));
    let _ = fs::remove_dir_all(&web_root);
    fs::create_dir_all(&web_root).expect("create temp EF_WEB_ROOT");
    fs::write(
        web_root.join("index.html"),
        "<!doctype html><title>ReconnectStress</title>",
    )
    .expect("write index.html");

    let port = pick_ephemeral_port();
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let allowed_origin = format!("http://127.0.0.1:{port}");
    let bin = env!("CARGO_BIN_EXE_ef-ws-multiplayer-gateway");

    let child = Command::new(bin)
        .env("EF_BIND_HOST", "127.0.0.1")
        .env("PORT", port.to_string())
        .env("EF_WEB_ROOT", &web_root)
        .env("EF_ALLOWED_ORIGINS", &allowed_origin)
        .env("EF_ALLOW_MISSING_ORIGIN", "true")
        .env("EF_AI_BACKEND", "offline")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn ef-ws-multiplayer-gateway binary");

    let guard = BinaryGuard { child, web_root };

    let deadline = Instant::now() + TEST_TIMEOUT;
    loop {
        if let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(100)) {
            let _ = s.write_all(
                b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
            );
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            if out.starts_with("HTTP/1.1 200 OK") {
                break;
            }
        }
        assert!(
            Instant::now() < deadline,
            "gateway binary did not become ready"
        );
        thread::sleep(Duration::from_millis(25));
    }

    // Create 4p Commander pod (seat 0 Desktop-style, seats 1-3 Browser-WASM-style).
    let mut seat0 = WsClient::connect(addr, None);
    seat0.send(&DedicatedClientMsg::CreateRoom(CreateRoomRequest {
        name: "G146 Reconnect Stress Pod".to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: false,
        chess_clock_secs: 0,
        creator_name: "StressHost0".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(202672),
    }));
    let (room_id, tok0): (RoomId, String) = seat0.wait_for("RoomCreated", |msg| match msg {
        DedicatedServerMsg::RoomCreated {
            room_id,
            seat: 0,
            reconnect_token,
            ..
        } => Some((room_id, reconnect_token)),
        _ => None,
    });

    let mut clients = vec![seat0];
    let mut tokens = vec![tok0];
    for (idx, deck_id) in [
        DeckId::BelobogCitadel,
        DeckId::XianzhouLuofu,
        DeckId::PenaconyReverie,
    ]
    .into_iter()
    .enumerate()
    {
        let expected_seat = (idx + 1) as u8;
        let mut ws = WsClient::connect(addr, Some(&allowed_origin));
        ws.send(&DedicatedClientMsg::JoinRoom {
            room_id: room_id.clone(),
            player_name: format!("StressSeat{expected_seat}"),
            password: None,
            deck_id,
            submitted_deck: None,
        });
        let tok = ws.wait_for("JoinedRoom", |msg| match msg {
            DedicatedServerMsg::JoinedRoom {
                seat,
                reconnect_token,
                ..
            } if seat == expected_seat => Some(reconnect_token),
            _ => None,
        });
        clients.push(ws);
        tokens.push(tok);
    }

    for cli in &mut clients {
        cli.send(&DedicatedClientMsg::SetAutoPassNoMoves { enabled: false });
        cli.send(&DedicatedClientMsg::SetReady { ready: true });
    }
    let all_ready = clients[0].wait_for("LobbyUpdated", |msg| match msg {
        DedicatedServerMsg::LobbyUpdated { lobby } => {
            (lobby.seats.len() == 4 && lobby.seats.iter().all(|s| s.ready)).then_some(true)
        }
        _ => None,
    });
    assert!(all_ready);

    clients[0].send(&DedicatedClientMsg::StartMatch);
    let mut latest_snaps = Vec::with_capacity(4);
    for (seat, cli) in clients.iter_mut().enumerate() {
        let snap = cli.wait_for("MatchStarted", |msg| match msg {
            DedicatedServerMsg::MatchStarted {
                seat: s, snapshot, ..
            } if usize::from(s) == seat => Some(snapshot),
            _ => None,
        });
        latest_snaps.push(snap);
    }
    let mut latest: [RedactedTableSnapshot; 4] = latest_snaps
        .try_into()
        .expect("four MatchStarted snapshots");
    if latest[0].session_phase == SessionPhase::Mulligan {
        for cli in &mut clients {
            cli.send(&DedicatedClientMsg::SubmitCommand {
                command: ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            });
        }
        for (seat, cli) in clients.iter_mut().enumerate() {
            latest[seat] = cli.wait_for("ActiveGame PlayerSnapshot", |msg| match msg {
                DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                    if snapshot.session_phase == SessionPhase::ActiveGame =>
                {
                    Some(snapshot)
                }
                _ => None,
            });
        }
    }
    assert_hands_disjoint_and_private(&latest);
    let original_hands: [BTreeSet<u64>; 4] = [
        hand_ids(&latest[0]),
        hand_ids(&latest[1]),
        hand_ids(&latest[2]),
        hand_ids(&latest[3]),
    ];

    // Malformed-frame isolation barrage from separate connections while 4 seats are live.
    // 1. Invalid UTF-8 text frame -> Close 1002.
    let mut bad_utf8 = WsClient::connect(addr, Some(&allowed_origin));
    bad_utf8.send_raw_text(&[0xFF, 0xFE, 0x80]);
    let utf8_close = bad_utf8.recv_frame().expect("close frame for invalid utf8");
    assert_eq!(
        close_code_from_frame(&utf8_close),
        Some(WS_CLOSE_PROTOCOL_ERROR),
        "expected WS close 1002 for invalid UTF-8"
    );

    // 2. Control-byte / malformed JSON text frame -> Error without crashing gateway.
    let mut bad_json = WsClient::connect(addr, Some(&allowed_origin));
    bad_json.send_raw_text(b"{\"cmd\":\"bad\x00\x07\"}");
    let json_err = bad_json.wait_for("malformed json Error", |msg| match msg {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(!json_err.is_empty());
    bad_json.close();

    // 3. Oversized frame header (MAX_WS_FRAME_BYTES + 1) -> Close 1009.
    let mut oversized = WsClient::connect(addr, Some(&allowed_origin));
    let mut raw_hdr = Vec::with_capacity(14);
    raw_hdr.push(0x81); // FIN + Text
    raw_hdr.push(0x80 | 127); // Masked + 64-bit length
    raw_hdr.extend_from_slice(&((MAX_WS_FRAME_BYTES as u64) + 1).to_be_bytes());
    raw_hdr.extend_from_slice(&CLIENT_MASK);
    oversized
        .stream
        .write_all(&raw_hdr)
        .expect("write oversized frame header");
    oversized.stream.flush().expect("flush oversized header");
    let big_close = oversized.recv_frame().expect("close frame for oversized");
    assert_eq!(
        close_code_from_frame(&big_close),
        Some(WS_CLOSE_MESSAGE_TOO_BIG),
        "expected WS close 1009 for oversized frame"
    );

    // 4. Unmasked client frame (RFC 6455 violation) -> Close 1002.
    let mut unmasked = WsClient::connect(addr, Some(&allowed_origin));
    write_ws_frame(&mut unmasked.stream, WsOpcode::Text, b"{}", None)
        .expect("write unmasked frame");
    let unmasked_close = unmasked.recv_frame().expect("close frame for unmasked");
    assert_eq!(
        close_code_from_frame(&unmasked_close),
        Some(WS_CLOSE_PROTOCOL_ERROR),
        "expected WS close 1002 for unmasked client frame"
    );

    // Gateway remains healthy after malformed-frame barrage.
    assert!(http_get(addr, "/healthz").contains("\"status\":\"ok\""));

    // Repeated mid-game disconnect/reconnect stress cycles across seats 1, 2, 3 (2 rounds each).
    let mut prev_seq: u64 = 0;
    for round in 0..2 {
        for target_seat in [1usize, 2, 3] {
            // Advance priority once so the monotonic room seq advances before reconnect.
            let holder = seat_index_of_priority(&latest[0]).expect("priority holder exists");
            let prev_priority = latest[0].priority_player;
            let prev_phase = latest[0].phase;
            let prev_turn = latest[0].turn_number;

            clients[holder].send(&DedicatedClientMsg::SubmitCommand {
                command: ClientCommand::PassPriority,
            });
            let (new_seq, updated0) =
                clients[0].wait_for("priority PlayerSnapshot", |msg| match msg {
                    DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. }
                        if snapshot.priority_player != prev_priority
                            || snapshot.phase != prev_phase
                            || snapshot.turn_number != prev_turn =>
                    {
                        Some((seq, snapshot))
                    }
                    _ => None,
                });
            assert!(
                new_seq > prev_seq,
                "round {round} seat {target_seat}: expected seq > {prev_seq}, got {new_seq}"
            );
            prev_seq = new_seq;
            latest[0] = updated0;

            // Disconnect target browser seat.
            let old = clients.remove(target_seat);
            old.close();
            thread::sleep(Duration::from_millis(60));

            // Forged and wrong-seat tokens fail closed on every cycle.
            let mut wrong = WsClient::connect(addr, Some(&allowed_origin));
            let other_seat = (target_seat + 1) % 4;
            wrong.send(&DedicatedClientMsg::ReconnectRoom {
                room_id: room_id.clone(),
                seat: target_seat as u8,
                token: tokens[other_seat].clone(),
            });
            let wrong_err = wrong.wait_for("wrong-seat Error", |msg| match msg {
                DedicatedServerMsg::Error { message } => Some(message),
                DedicatedServerMsg::ReconnectedRoom { .. } => {
                    panic!("wrong-seat token must never reclaim seat {target_seat}")
                }
                _ => None,
            });
            assert!(!wrong_err.is_empty());
            assert_eq!(wrong.recv_frame().map(|f| f.opcode), Some(WsOpcode::Close));
            wrong.close();

            // Reconnect cleanly with valid token and verify monotonic last_seq + exact hand.
            let mut restored = WsClient::connect(addr, Some(&allowed_origin));
            restored.send(&DedicatedClientMsg::ReconnectRoom {
                room_id: room_id.clone(),
                seat: target_seat as u8,
                token: tokens[target_seat].clone(),
            });
            let (last_seq, reconnected_snap) =
                restored.wait_for("ReconnectedRoom", |msg| match msg {
                    DedicatedServerMsg::ReconnectedRoom {
                        room_id: r,
                        seat,
                        match_started: true,
                        snapshot: Some(snap),
                        last_seq,
                        ..
                    } if r == room_id && usize::from(seat) == target_seat => Some((last_seq, snap)),
                    DedicatedServerMsg::Error { message } => {
                        panic!("valid reconnect failed for seat {target_seat}: {message}")
                    }
                    _ => None,
                });
            assert!(
                last_seq >= prev_seq,
                "round {round} seat {target_seat}: expected last_seq >= {prev_seq}, got {last_seq}"
            );
            prev_seq = last_seq;
            assert_eq!(hand_ids(&reconnected_snap), original_hands[target_seat]);

            clients.insert(target_seat, restored);
            latest[target_seat] = reconnected_snap;

            // Sync remaining clients and confirm closed decklists + hand isolation after reconnect.
            for (idx, cli) in clients.iter_mut().enumerate() {
                if let Some((s, snap)) = cli.drain_latest_snapshot() {
                    if s > prev_seq {
                        prev_seq = s;
                    }
                    latest[idx] = snap;
                }
                cli.send(&DedicatedClientMsg::RequestSeatDecklists);
                let entries = cli.wait_for("SeatDecklists", |msg| match msg {
                    DedicatedServerMsg::SeatDecklists { entries, .. } => Some(entries),
                    _ => None,
                });
                assert_decklists_redacted(idx as u8, &entries);
            }
            assert_hands_disjoint_and_private(&latest);
        }
    }

    for cli in clients {
        cli.close();
    }

    guard.shutdown();
    assert!(
        TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_err(),
        "gateway listening socket should be closed after shutdown"
    );
}
