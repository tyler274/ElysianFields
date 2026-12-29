#![forbid(unsafe_code)]
//! Live-binary cross-play E2E test spawning `CARGO_BIN_EXE_ef-ws-multiplayer-gateway`
//! on `127.0.0.1:<ephemeral>` with a temporary `EF_WEB_ROOT` and explicit
//! `EF_ALLOWED_ORIGINS` allowlist:
//! - 1 Desktop-style WebSocket client (no `Origin` header)
//! - 3 Browser-WASM-protocol WebSocket clients (`Origin: http://127.0.0.1:<port>`)
//! - Verifies rogue-origin rejection, `Closed` decklist privacy, `SetReady`/`StartMatch`,
//!   turn-1 `KeepHand`/priority/out-of-turn rejection, fog-of-war isolation,
//!   forged/wrong-seat `ReconnectRoom` rejection, valid reconnect recovery, and clean shutdown.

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
    MAX_WS_FRAME_BYTES, WS_CLOSE_NORMAL, WsFrame, WsOpcode, encode_close_payload, try_pop_ws_frame,
    write_ws_frame,
};

const TEST_TIMEOUT: Duration = Duration::from_secs(8);
const RFC_SAMPLE_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const CLIENT_MASK: [u8; 4] = [0x41, 0x5A, 0x19, 0x6E];

static TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);

struct GatewayChildGuard {
    child: Child,
    web_root: PathBuf,
}

impl GatewayChildGuard {
    fn shutdown(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.web_root);
    }
}

impl Drop for GatewayChildGuard {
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

fn raw_ws_upgrade_status(addr: SocketAddr, origin: Option<&str>) -> (TcpStream, Vec<u8>, String) {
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
    let head = std::str::from_utf8(&buf[..head_end])
        .expect("utf-8 handshake")
        .to_owned();
    let _ = buf.drain(..head_end);
    (stream, buf, head)
}

struct WsClient {
    stream: TcpStream,
    buf: Vec<u8>,
}

impl WsClient {
    fn connect(addr: SocketAddr, origin: Option<&str>) -> Self {
        let (stream, buf, head) = raw_ws_upgrade_status(addr, origin);
        assert!(
            head.starts_with("HTTP/1.1 101 Switching Protocols"),
            "unexpected handshake response for origin={origin:?}: {head}"
        );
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
                if frame.opcode == WsOpcode::Text
                    && let Ok(msg) = serde_json::from_slice::<DedicatedServerMsg>(&frame.payload)
                    && let DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                    | DedicatedServerMsg::MatchStarted { snapshot, .. } = msg
                {
                    latest = Some(snapshot);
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
fn desktop_and_three_browser_ws_clients_crossplay_on_live_gateway_binary() {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let web_root =
        std::env::temp_dir().join(format!("ef_g146_xplay_bin_{}_{}", std::process::id(), seq));
    let _ = fs::remove_dir_all(&web_root);
    fs::create_dir_all(&web_root).expect("create temp EF_WEB_ROOT");
    fs::write(
        web_root.join("index.html"),
        "<!doctype html><title>Crossplay</title>",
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

    let guard = GatewayChildGuard { child, web_root };

    // Wait for HTTP readiness and verify isolation headers.
    let deadline = Instant::now() + TEST_TIMEOUT;
    let health = loop {
        if let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(100)) {
            let _ = s.write_all(
                b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
            );
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            if out.starts_with("HTTP/1.1 200 OK") {
                break out;
            }
        }
        assert!(
            Instant::now() < deadline,
            "gateway binary did not become ready"
        );
        thread::sleep(Duration::from_millis(25));
    };
    assert!(health.contains("Cross-Origin-Opener-Policy: same-origin"));
    assert!(health.contains("Cross-Origin-Embedder-Policy: require-corp"));
    assert!(health.contains("X-Content-Type-Options: nosniff"));
    assert!(http_get(addr, "/readyz").contains("\"ready\":true"));
    assert!(http_get(addr, "/").contains("Crossplay"));

    // Explicit origin allowlist rejects rogue browser origins.
    let (_, _, rogue_head) = raw_ws_upgrade_status(addr, Some("https://evil.example"));
    assert!(
        rogue_head.starts_with("HTTP/1.1 403 Forbidden"),
        "expected 403 for rogue origin, got: {rogue_head}"
    );

    // Seat 0: Desktop-style WS client (no Origin header).
    let mut seat0 = WsClient::connect(addr, None);
    seat0.send(&DedicatedClientMsg::CreateRoom(CreateRoomRequest {
        name: "G146 Crossplay Live Binary Pod".to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: false,
        chess_clock_secs: 0,
        creator_name: "DesktopHost0".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(202668),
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

    // Seats 1-3: Browser-WASM-protocol WS clients with explicit allowed Origin.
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
            player_name: format!("BrowserWasm{expected_seat}"),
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

    // Closed decklists stay redacted across all 4 seats before match start.
    for (viewer, cli) in clients.iter_mut().enumerate() {
        cli.send(&DedicatedClientMsg::RequestSeatDecklists);
        let entries = cli.wait_for("SeatDecklists", |msg| match msg {
            DedicatedServerMsg::SeatDecklists { entries, .. } => Some(entries),
            _ => None,
        });
        assert_decklists_redacted(viewer as u8, &entries);
    }

    // Disable auto-pass for manual priority testing, ready up all 4 seats, and start match.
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
    assert_hands_disjoint_and_private(&latest);
    let seat2_original_hand = hand_ids(&latest[2]);

    // Turn-1 setup: keep opening hands if match begins in London Mulligan.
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
        assert_hands_disjoint_and_private(&latest);
    }

    // Out-of-turn priority pass must fail closed with CommandRejected.
    let initial_holder =
        seat_index_of_priority(&latest[0]).expect("active game has a priority holder");
    let non_holder = (initial_holder + 1) % 4;
    clients[non_holder].send(&DedicatedClientMsg::SubmitCommand {
        command: ClientCommand::PassPriority,
    });
    let out_of_turn_err =
        clients[non_holder].wait_for("out-of-turn CommandRejected", |msg| match msg {
            DedicatedServerMsg::CommandRejected { reason } => Some(reason),
            _ => None,
        });
    assert!(!out_of_turn_err.is_empty());

    // Drive manual turn-1 priority passes across live seats.
    let mut visited_priority_seats = BTreeSet::new();
    visited_priority_seats.insert(initial_holder);
    for _ in 0..4 {
        let holder = seat_index_of_priority(&latest[0]).expect("priority holder exists");
        let prev_priority = latest[0].priority_player;
        let prev_phase = latest[0].phase;
        let prev_turn = latest[0].turn_number;

        clients[holder].send(&DedicatedClientMsg::SubmitCommand {
            command: ClientCommand::PassPriority,
        });
        let updated0 = clients[0].wait_for("priority transition", |msg| match msg {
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
        "expected priority to visit multiple live seats, saw {visited_priority_seats:?}"
    );

    // Confirm fog-of-war remains intact across all 4 clients after turn-1 transitions.
    for (idx, cli) in clients.iter_mut().enumerate() {
        if let Some(snap) = cli.drain_latest_snapshot() {
            latest[idx] = snap;
        }
    }
    assert_hands_disjoint_and_private(&latest);

    // Disconnect browser seat 2 and verify forged/wrong-seat reconnect tokens fail closed.
    let old_seat2 = clients.remove(2);
    old_seat2.close();
    thread::sleep(Duration::from_millis(80));

    let mut forged = WsClient::connect(addr, Some(&allowed_origin));
    forged.send(&DedicatedClientMsg::ReconnectRoom {
        room_id: room_id.clone(),
        seat: 2,
        token: "0000000000000000".to_owned(),
    });
    let forged_err = forged.wait_for("forged token Error", |msg| match msg {
        DedicatedServerMsg::Error { message } => Some(message),
        DedicatedServerMsg::ReconnectedRoom { .. } => {
            panic!("forged token must never reclaim seat 2")
        }
        _ => None,
    });
    assert!(!forged_err.is_empty());
    assert_eq!(forged.recv_frame().map(|f| f.opcode), Some(WsOpcode::Close));
    forged.close();

    let mut wrong_seat = WsClient::connect(addr, Some(&allowed_origin));
    wrong_seat.send(&DedicatedClientMsg::ReconnectRoom {
        room_id: room_id.clone(),
        seat: 2,
        token: tokens[0].clone(),
    });
    let wrong_err = wrong_seat.wait_for("wrong-seat token Error", |msg| match msg {
        DedicatedServerMsg::Error { message } => Some(message),
        DedicatedServerMsg::ReconnectedRoom { .. } => {
            panic!("wrong-seat token must never reclaim seat 2")
        }
        _ => None,
    });
    assert!(!wrong_err.is_empty());
    assert_eq!(
        wrong_seat.recv_frame().map(|f| f.opcode),
        Some(WsOpcode::Close)
    );
    wrong_seat.close();

    // Valid reconnect restores seat 2 cleanly with identical private hand and zero leaks.
    let mut restored_seat2 = WsClient::connect(addr, Some(&allowed_origin));
    restored_seat2.send(&DedicatedClientMsg::ReconnectRoom {
        room_id: room_id.clone(),
        seat: 2,
        token: tokens[2].clone(),
    });
    let restored_snap = restored_seat2.wait_for("ReconnectedRoom", |msg| match msg {
        DedicatedServerMsg::ReconnectedRoom {
            room_id: r,
            seat: 2,
            match_started: true,
            snapshot: Some(snap),
            ..
        } if r == room_id => Some(snap),
        DedicatedServerMsg::Error { message } => {
            panic!("valid seat 2 reconnect failed unexpectedly: {message}")
        }
        _ => None,
    });
    assert_eq!(hand_ids(&restored_snap), seat2_original_hand);
    latest[2] = restored_snap;
    assert_hands_disjoint_and_private(&latest);

    restored_seat2.close();
    for cli in clients {
        cli.close();
    }

    // Terminate the binary cleanly and confirm its listening port is released.
    guard.shutdown();
    assert!(
        TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_err(),
        "gateway listening socket should be closed after shutdown"
    );
}
