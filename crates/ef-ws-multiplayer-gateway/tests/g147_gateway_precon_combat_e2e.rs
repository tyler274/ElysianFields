#![forbid(unsafe_code)]
//! Live-binary 4-player Commander precon combat/stack cross-play E2E test spawning
//! `CARGO_BIN_EXE_ef-ws-multiplayer-gateway` on an ephemeral loopback port with:
//! - 1 Desktop-style WebSocket client (no `Origin`)
//! - 3 Browser-WASM-protocol WebSocket clients (`Origin: http://127.0.0.1:<port>`)
//! - 1 Spectator WebSocket client (`Origin: http://127.0.0.1:<port>`)
//!
//! Verifies distinct precon selection, `Closed` decklist redaction, real land/mana/
//! combat/stack command handling, out-of-turn rejection, turn/phase sync across all
//! 5 connections, strict hidden-zone/spectator isolation, concession cleanup, and
//! clean binary shutdown releasing the loopback port.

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
    SpectatorTableSnapshot,
};
use ef_commander_live_session::{ClientCommand, DeckId, RedactedTableSnapshot, SessionPhase};
use ef_format_ruleset_engine::FormatId;
use ef_ws_multiplayer_gateway::{
    MAX_WS_FRAME_BYTES, WS_CLOSE_NORMAL, WsFrame, WsOpcode, encode_close_payload, try_pop_ws_frame,
    write_ws_frame,
};

const TEST_TIMEOUT: Duration = Duration::from_secs(8);
const RFC_SAMPLE_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const CLIENT_MASK: [u8; 4] = [0x37, 0xA2, 0x5C, 0x11];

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

fn raw_ws_upgrade(addr: SocketAddr, origin: Option<&str>) -> (TcpStream, Vec<u8>, String) {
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
        let (stream, buf, head) = raw_ws_upgrade(addr, origin);
        assert!(
            head.starts_with("HTTP/1.1 101 Switching Protocols"),
            "unexpected ws handshake for origin={origin:?}: {head}"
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
                WsOpcode::Text => return serde_json::from_slice(&frame.payload).ok(),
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

    fn drain_latest_player_snapshot(&mut self) -> Option<RedactedTableSnapshot> {
        self.stream
            .set_read_timeout(Some(Duration::from_millis(80)))
            .expect("short read timeout");
        let mut latest = None;
        let mut tmp = [0u8; 4096];
        loop {
            while let Some(frame) = try_pop_ws_frame(&mut self.buf, false, MAX_WS_FRAME_BYTES)
                .expect("decode buffered frame")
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

    fn drain_latest_spectator_snapshot(&mut self) -> Option<SpectatorTableSnapshot> {
        self.stream
            .set_read_timeout(Some(Duration::from_millis(80)))
            .expect("short read timeout");
        let mut latest = None;
        let mut tmp = [0u8; 4096];
        loop {
            while let Some(frame) = try_pop_ws_frame(&mut self.buf, false, MAX_WS_FRAME_BYTES)
                .expect("decode buffered frame")
            {
                if frame.opcode == WsOpcode::Text
                    && let Ok(msg) = serde_json::from_slice::<DedicatedServerMsg>(&frame.payload)
                    && let DedicatedServerMsg::SpectatorSnapshot { snapshot, .. }
                    | DedicatedServerMsg::SpectatorMatchStarted { snapshot, .. } = msg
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

fn hand_ids(snap: &RedactedTableSnapshot) -> BTreeSet<u64> {
    snap.viewer_hand.iter().map(|c| c.object_id.0).collect()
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

fn assert_strict_isolation_and_sync(
    players: &[RedactedTableSnapshot; 4],
    spectator: &SpectatorTableSnapshot,
) {
    let hands: Vec<BTreeSet<u64>> = players.iter().map(hand_ids).collect();
    for i in 0..4 {
        for j in (i + 1)..4 {
            assert!(
                hands[i].is_disjoint(&hands[j]),
                "seats {i} and {j} share private hand IDs"
            );
        }
    }

    let mut spectator_ids = BTreeSet::new();
    for card in &spectator.exile_zone {
        spectator_ids.insert(card.card.object_id.0);
    }
    for seat in &spectator.seats {
        for card in seat
            .battlefield
            .iter()
            .chain(seat.graveyard.iter())
            .chain(seat.command_zone.iter())
        {
            spectator_ids.insert(card.card.object_id.0);
        }
    }
    for (owner_idx, owner_hand) in hands.iter().enumerate() {
        assert!(
            owner_hand.is_disjoint(&spectator_ids),
            "spectator snapshot leaked seat {owner_idx} hand IDs"
        );
    }

    let ref_turn = players[0].turn_number;
    let ref_phase = players[0].phase;
    let ref_active = players[0].active_player;
    let ref_priority = players[0].priority_player;
    assert_eq!(spectator.turn_number, ref_turn);
    assert_eq!(spectator.phase, ref_phase);
    assert_eq!(spectator.active_player, ref_active);
    assert_eq!(spectator.priority_player, ref_priority);
    for (idx, snap) in players.iter().enumerate() {
        assert_eq!(snap.turn_number, ref_turn, "seat {idx} turn drift");
        assert_eq!(snap.phase, ref_phase, "seat {idx} phase drift");
        assert_eq!(snap.active_player, ref_active, "seat {idx} active drift");
        assert_eq!(
            snap.priority_player, ref_priority,
            "seat {idx} priority drift"
        );
        let mut public_ids = BTreeSet::new();
        for card in &snap.exile_zone {
            public_ids.insert(card.object_id.0);
        }
        for seat in &snap.seats {
            for card in seat
                .battlefield
                .iter()
                .chain(seat.graveyard.iter())
                .chain(seat.command_zone.iter())
            {
                public_ids.insert(card.object_id.0);
            }
        }
        for (owner_idx, owner_hand) in hands.iter().enumerate() {
            assert!(
                owner_hand.is_disjoint(&public_ids),
                "viewer {idx} public zones leaked seat {owner_idx} hand IDs"
            );
        }
    }
}

fn seat_index_of_priority(snap: &RedactedTableSnapshot) -> Option<usize> {
    let target = snap.priority_player?;
    snap.seats.iter().position(|s| s.player == target)
}

#[test]
fn gateway_4p_precon_combat_stack_sync_and_spectator_redaction() {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let web_root =
        std::env::temp_dir().join(format!("ef_g147_precon_bin_{}_{}", std::process::id(), seq));
    let _ = fs::remove_dir_all(&web_root);
    fs::create_dir_all(&web_root).expect("create temp EF_WEB_ROOT");
    fs::write(
        web_root.join("index.html"),
        "<!doctype html><title>PreconCombat</title>",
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
        assert!(Instant::now() < deadline, "gateway binary did not start");
        thread::sleep(Duration::from_millis(25));
    }

    // Seat 0: Desktop WS client (no Origin header) with AstralExpress precon.
    let mut seat0 = WsClient::connect(addr, None);
    seat0.send(&DedicatedClientMsg::CreateRoom(CreateRoomRequest {
        name: "G147 Precon Combat Pod".to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 0,
        creator_name: "DesktopHost0".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(202614715),
    }));
    let room_id: RoomId = seat0.wait_for("RoomCreated", |msg| match msg {
        DedicatedServerMsg::RoomCreated {
            room_id, seat: 0, ..
        } => Some(room_id),
        _ => None,
    });

    // Seats 1-3: Browser WS clients with distinct precons.
    let mut clients = vec![seat0];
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
            player_name: format!("BrowserSeat{expected_seat}"),
            password: None,
            deck_id,
            submitted_deck: None,
        });
        ws.wait_for("JoinedRoom", |msg| match msg {
            DedicatedServerMsg::JoinedRoom { seat, .. } if seat == expected_seat => Some(()),
            _ => None,
        });
        clients.push(ws);
    }

    // Spectator WS client.
    let mut spectator_ws = WsClient::connect(addr, Some(&allowed_origin));
    spectator_ws.send(&DedicatedClientMsg::SpectateRoom {
        room_id: room_id.clone(),
        spectator_name: "Observer".to_owned(),
    });
    spectator_ws.wait_for("SpectatingRoom", |msg| match msg {
        DedicatedServerMsg::SpectatingRoom { room_id: r, .. } if r == room_id => Some(()),
        _ => None,
    });

    // Verify closed decklist privacy before start.
    for (viewer, cli) in clients.iter_mut().enumerate() {
        cli.send(&DedicatedClientMsg::RequestSeatDecklists);
        let entries = cli.wait_for("SeatDecklists", |msg| match msg {
            DedicatedServerMsg::SeatDecklists { entries, .. } => Some(entries),
            _ => None,
        });
        assert_decklists_redacted(viewer as u8, &entries);
    }

    for cli in &mut clients {
        cli.send(&DedicatedClientMsg::SetAutoPassNoMoves { enabled: false });
        cli.send(&DedicatedClientMsg::SetReady { ready: true });
    }
    clients[0].wait_for("LobbyUpdated all ready", |msg| match msg {
        DedicatedServerMsg::LobbyUpdated { lobby } => {
            (lobby.seats.len() == 4 && lobby.seats.iter().all(|s| s.ready)).then_some(())
        }
        _ => None,
    });

    clients[0].send(&DedicatedClientMsg::StartMatch);
    let mut started_snaps = Vec::with_capacity(4);
    for (seat, cli) in clients.iter_mut().enumerate() {
        let snap = cli.wait_for("MatchStarted", |msg| match msg {
            DedicatedServerMsg::MatchStarted {
                seat: s, snapshot, ..
            } if usize::from(s) == seat => Some(snapshot),
            _ => None,
        });
        started_snaps.push(snap);
    }
    let mut latest: [RedactedTableSnapshot; 4] = started_snaps
        .try_into()
        .expect("four MatchStarted snapshots");
    let mut latest_spec = spectator_ws.wait_for("SpectatorMatchStarted", |msg| match msg {
        DedicatedServerMsg::SpectatorMatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });
    assert_strict_isolation_and_sync(&latest, &latest_spec);

    // Complete London Mulligan KeepHand across all 4 seats.
    if latest[0].session_phase == SessionPhase::Mulligan {
        for cli in &mut clients {
            cli.send(&DedicatedClientMsg::SubmitCommand {
                command: ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            });
        }
        for (seat, cli) in clients.iter_mut().enumerate() {
            latest[seat] = cli.wait_for("ActiveGame snapshot", |msg| match msg {
                DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                    if snapshot.session_phase == SessionPhase::ActiveGame =>
                {
                    Some(snapshot)
                }
                _ => None,
            });
        }
        latest_spec = spectator_ws.wait_for("ActiveGame spectator", |msg| match msg {
            DedicatedServerMsg::SpectatorSnapshot { snapshot, .. }
                if snapshot.session_phase == SessionPhase::ActiveGame =>
            {
                Some(snapshot)
            }
            _ => None,
        });
        assert_strict_isolation_and_sync(&latest, &latest_spec);
    }

    let active_idx = seat_index_of_priority(&latest[0]).expect("active priority holder");
    let other_idx = (active_idx + 1) % 4;

    // Out-of-turn combat command fails closed with CommandRejected.
    clients[other_idx].send(&DedicatedClientMsg::SubmitCommand {
        command: ClientCommand::DeclareAttackers {
            declarations: Vec::new(),
        },
    });
    let reject =
        clients[other_idx].wait_for("out-of-turn DeclareAttackers reject", |msg| match msg {
            DedicatedServerMsg::CommandRejected { reason } => Some(reason),
            _ => None,
        });
    assert!(!reject.is_empty());

    // Play a real land from the active precon hand if present, then tap it for mana.
    if let Some(land) = latest[active_idx]
        .viewer_hand
        .iter()
        .find(|c| format!("{:?}", c.kind) == "Land")
        .cloned()
    {
        clients[active_idx].send(&DedicatedClientMsg::SubmitCommand {
            command: ClientCommand::PlayLand {
                object_id: land.object_id,
            },
        });
        latest[active_idx] = clients[active_idx].wait_for("PlayLand snapshot", |msg| match msg {
            DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                if snapshot
                    .seats
                    .iter()
                    .flat_map(|s| &s.battlefield)
                    .any(|c| c.object_id == land.object_id) =>
            {
                Some(snapshot)
            }
            _ => None,
        });
        if let Some(color) = land.mana_production.first().copied() {
            clients[active_idx].send(&DedicatedClientMsg::SubmitCommand {
                command: ClientCommand::TapForMana {
                    object_id: land.object_id,
                    color,
                },
            });
            latest[active_idx] =
                clients[active_idx].wait_for("TapForMana snapshot", |msg| match msg {
                    DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                        if snapshot
                            .seats
                            .iter()
                            .flat_map(|s| &s.battlefield)
                            .any(|c| c.object_id == land.object_id && c.tapped) =>
                    {
                        Some(snapshot)
                    }
                    _ => None,
                });
        }
    }

    // Drive priority passes into DeclareAttackers and verify full 5-client sync.
    let mut reached_declare_attackers = false;
    for _ in 0..16 {
        if format!("{:?}", latest[0].phase).contains("DeclareAttackers") {
            reached_declare_attackers = true;
            break;
        }
        let holder = seat_index_of_priority(&latest[0]).expect("priority holder");
        let prev_phase = latest[0].phase;
        let prev_prio = latest[0].priority_player;
        clients[holder].send(&DedicatedClientMsg::SubmitCommand {
            command: ClientCommand::PassPriority,
        });
        latest[0] = clients[0].wait_for("phase/priority advance", |msg| match msg {
            DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                if snapshot.phase != prev_phase || snapshot.priority_player != prev_prio =>
            {
                Some(snapshot)
            }
            _ => None,
        });
    }
    assert!(
        reached_declare_attackers,
        "must reach DeclareAttackers via real priority passes"
    );

    // Out-of-turn DeclareBlockers fails closed while in DeclareAttackers.
    clients[other_idx].send(&DedicatedClientMsg::SubmitCommand {
        command: ClientCommand::DeclareBlockers {
            declarations: Vec::new(),
        },
    });
    let blk_reject = clients[other_idx].wait_for("DeclareBlockers reject", |msg| match msg {
        DedicatedServerMsg::CommandRejected { reason } => Some(reason),
        _ => None,
    });
    assert!(!blk_reject.is_empty());

    // Active player submits legal DeclareAttackers (empty) and syncs across all 5 clients.
    let atk_holder = seat_index_of_priority(&latest[0]).expect("attacker priority");
    clients[atk_holder].send(&DedicatedClientMsg::SubmitCommand {
        command: ClientCommand::DeclareAttackers {
            declarations: Vec::new(),
        },
    });
    thread::sleep(Duration::from_millis(80));
    for (idx, cli) in clients.iter_mut().enumerate() {
        if let Some(snap) = cli.drain_latest_player_snapshot() {
            latest[idx] = snap;
        }
    }
    if let Some(spec) = spectator_ws.drain_latest_spectator_snapshot() {
        latest_spec = spec;
    }
    assert_strict_isolation_and_sync(&latest, &latest_spec);

    // Cleanly concede remaining seats -> GameOver with single survivor.
    for cli in clients.iter_mut().skip(1) {
        cli.send(&DedicatedClientMsg::SubmitCommand {
            command: ClientCommand::Concede,
        });
    }
    let game_over = clients[0].wait_for("GameOver snapshot", |msg| match msg {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
            if matches!(snapshot.session_phase, SessionPhase::GameOver { .. }) =>
        {
            Some(snapshot)
        }
        _ => None,
    });
    assert_eq!(
        game_over.session_phase,
        SessionPhase::GameOver {
            winner: Some(game_over.seats[0].player)
        }
    );

    spectator_ws.close();
    for cli in clients {
        cli.close();
    }

    guard.shutdown();
    assert!(
        TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_err(),
        "gateway listening socket must be released on shutdown"
    );
}
