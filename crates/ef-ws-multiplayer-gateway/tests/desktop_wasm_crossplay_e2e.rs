//! End-to-end live 4-player Commander + 1 Spectator cross-platform match suite.
//!
//! Spawns a real `DedicatedCommanderServer` (`127.0.0.1:0` EFNT TCP) and a real
//! `WsMultiplayerGateway` (`127.0.0.1:0` HTTP/1.1 + RFC 6455 WebSocket relay),
//! then drives:
//! - 2 Desktop TCP clients (Seats 0 and 1 via `DedicatedServerClient`)
//! - 2 Browser WebSocket clients (Seats 2 and 3 via real RFC 6455 handshake + masked frames)
//! - 1 Spectator WebSocket client (strict zero hidden-card leak verification)
//!
//! Exercises password gating (including wrong-password rejection on both transports),
//! lobby sync, Rule-0 bracket configuration and non-admin rejection, ready-up,
//! London mulligans, turn progression (`PlayLand`, `CastSpell`/`AutoTapAndCast`,
//! `PassPriority`) across Desktop AND Browser seats, mid-game disconnect + reconnect
//! catchup for a Browser WS seat (including wrong-token rejection), state-digest
//! equality across all 4 seats + spectator + `.efreplay` export, and clean shutdown.

use std::collections::BTreeSet;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use ef_commander_dedicated_server::{
    CreateRoomRequest, DEFAULT_MAX_PAYLOAD_BYTES, DedicatedClientMsg, DedicatedCommanderServer,
    DedicatedServerClient, DedicatedServerConfig, DedicatedServerMsg, SpectatorTableSnapshot,
    encode_client_frame, try_pop_server_frame, verify_efreplay_jsonl,
};
use ef_commander_live_session::{
    ClientCommand, DeckId, LegalActionSummary, RedactedTableSnapshot, SessionPhase,
};
use ef_commander_tcp_net::SERVER_SEAT_ID;
use ef_format_ruleset_engine::{FormatId, LobbyRulesetOverride};
use ef_ws_multiplayer_gateway::{
    MAX_WS_FRAME_BYTES, WS_CLOSE_NORMAL, WsFrame, WsGatewayConfig, WsMultiplayerGateway, WsOpcode,
    compute_websocket_accept, encode_close_payload, try_pop_ws_frame, write_ws_frame,
};
use serde_json::Value;

const TEST_TIMEOUT: Duration = Duration::from_secs(5);
const ROOM_PASSWORD: &str = "astral-crossplay-gate";
const RULE0_BRACKET_LABEL: &str = "Bracket 2 - Core Pod";
const CLIENT_KEY_PREFIX: &str = "ef-crossplay-ws";

fn localhost_ephemeral() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WsWireMode {
    JsonText,
    BinaryEfnt,
}

struct BrowserWsClient {
    stream: TcpStream,
    buf: Vec<u8>,
    mode: WsWireMode,
    mask: [u8; 4],
    next_seq: u64,
    last_server_seq: u64,
    bound_seat: u8,
}

impl BrowserWsClient {
    fn connect(addr: SocketAddr, mode: WsWireMode, seed: u8) -> Self {
        let mut stream = TcpStream::connect_timeout(&addr, TEST_TIMEOUT).expect("connect ws");
        let _ = stream.set_nodelay(true);
        stream
            .set_read_timeout(Some(TEST_TIMEOUT))
            .expect("set ws read timeout");
        stream
            .set_write_timeout(Some(TEST_TIMEOUT))
            .expect("set ws write timeout");

        let raw_key = format!("{CLIENT_KEY_PREFIX}-{seed:02x}====");
        // Build a valid 16-byte base64 key per RFC 6455 section 4.1.
        let ws_key = ef_ws_multiplayer_gateway::base64_encode(raw_key.as_bytes()[..16].as_ref());
        let expected_accept = compute_websocket_accept(&ws_key);

        let req = format!(
            "GET /ws HTTP/1.1\r\n\
             Host: {addr}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: {ws_key}\r\n\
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
            "unexpected ws handshake response: {head}"
        );
        let accept = head
            .split("\r\n")
            .find_map(|line| {
                let (k, v) = line.split_once(':')?;
                k.trim()
                    .eq_ignore_ascii_case("sec-websocket-accept")
                    .then(|| v.trim().to_string())
            })
            .expect("Sec-WebSocket-Accept present");
        assert_eq!(accept, expected_accept, "RFC 6455 accept mismatch");
        let _ = buf.drain(..head_end);

        Self {
            stream,
            buf,
            mode,
            mask: [0x37 ^ seed, 0xFA, 0x21 ^ seed, 0x3D],
            next_seq: 1,
            last_server_seq: 0,
            bound_seat: SERVER_SEAT_ID,
        }
    }

    fn send(&mut self, msg: &DedicatedClientMsg) {
        match self.mode {
            WsWireMode::JsonText => {
                let json = serde_json::to_vec(msg).expect("serialize client msg");
                write_ws_frame(&mut self.stream, WsOpcode::Text, &json, Some(self.mask))
                    .expect("send masked json text frame");
            }
            WsWireMode::BinaryEfnt => {
                let header_seat = match msg {
                    DedicatedClientMsg::ReconnectRoom { seat, .. } => *seat,
                    DedicatedClientMsg::CreateRoom(_)
                    | DedicatedClientMsg::JoinRoom { .. }
                    | DedicatedClientMsg::SpectateRoom { .. }
                    | DedicatedClientMsg::ListRooms => SERVER_SEAT_ID,
                    _ => self.bound_seat,
                };
                let frame = encode_client_frame(
                    header_seat,
                    self.next_seq,
                    self.last_server_seq,
                    msg,
                    DEFAULT_MAX_PAYLOAD_BYTES,
                )
                .expect("encode efnt client frame");
                self.next_seq = self.next_seq.saturating_add(1);
                write_ws_frame(&mut self.stream, WsOpcode::Binary, &frame, Some(self.mask))
                    .expect("send masked binary efnt frame");
            }
        }
    }

    fn update_bound_seat(&mut self, msg: &DedicatedServerMsg) {
        match msg {
            DedicatedServerMsg::RoomCreated { seat, .. }
            | DedicatedServerMsg::JoinedRoom { seat, .. }
            | DedicatedServerMsg::ReconnectedRoom { seat, .. }
            | DedicatedServerMsg::SeatChanged { seat, .. } => {
                self.bound_seat = *seat;
            }
            DedicatedServerMsg::LeftRoom { .. } | DedicatedServerMsg::Kicked { .. } => {
                self.bound_seat = SERVER_SEAT_ID;
            }
            _ => {}
        }
    }

    fn recv_frame(&mut self, timeout: Duration) -> Option<WsFrame> {
        self.stream
            .set_read_timeout(Some(timeout))
            .expect("set read timeout");
        let deadline = Instant::now() + timeout;
        let mut tmp = [0u8; 4096];
        loop {
            if let Some(frame) = try_pop_ws_frame(&mut self.buf, false, MAX_WS_FRAME_BYTES)
                .expect("decode server ws frame")
            {
                return Some(frame);
            }
            if Instant::now() >= deadline {
                return None;
            }
            match self.stream.read(&mut tmp) {
                Ok(0) => panic!("unexpected eof waiting for ws frame"),
                Ok(n) => self.buf.extend_from_slice(&tmp[..n]),
                Err(err)
                    if matches!(
                        err.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) =>
                {
                    if Instant::now() >= deadline {
                        return None;
                    }
                }
                Err(err) => panic!("ws read failed: {err}"),
            }
        }
    }

    fn decode_server_frame(&mut self, frame: WsFrame) -> DedicatedServerMsg {
        let msg = match self.mode {
            WsWireMode::JsonText => {
                assert_eq!(frame.opcode, WsOpcode::Text, "expected text ws frame");
                serde_json::from_slice(&frame.payload).expect("deserialize DedicatedServerMsg")
            }
            WsWireMode::BinaryEfnt => {
                assert_eq!(frame.opcode, WsOpcode::Binary, "expected binary ws frame");
                let mut rx = frame.payload;
                let decoded = try_pop_server_frame(&mut rx, DEFAULT_MAX_PAYLOAD_BYTES)
                    .expect("valid efnt server frame")
                    .expect("complete efnt server frame");
                assert!(rx.is_empty(), "trailing bytes in binary efnt ws frame");
                self.last_server_seq = decoded.header.seq;
                decoded.message
            }
        };
        self.update_bound_seat(&msg);
        msg
    }

    fn recv_msg_timeout(&mut self, timeout: Duration) -> Option<DedicatedServerMsg> {
        let frame = self.recv_frame(timeout)?;
        Some(self.decode_server_frame(frame))
    }

    fn drain_events(&mut self) -> Vec<DedicatedServerMsg> {
        self.stream
            .set_nonblocking(true)
            .expect("enable nonblocking drain");
        let mut tmp = [0u8; 4096];
        loop {
            match self.stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => self.buf.extend_from_slice(&tmp[..n]),
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(err) => panic!("ws nonblocking drain failed: {err}"),
            }
        }
        self.stream
            .set_nonblocking(false)
            .expect("restore blocking mode");

        let mut out = Vec::new();
        while let Some(frame) = try_pop_ws_frame(&mut self.buf, false, MAX_WS_FRAME_BYTES)
            .expect("decode server ws frame")
        {
            out.push(self.decode_server_frame(frame));
        }
        out
    }

    fn wait_for<F, T>(&mut self, label: &str, mut pred: F) -> T
    where
        F: FnMut(DedicatedServerMsg) -> Option<T>,
    {
        let deadline = Instant::now() + TEST_TIMEOUT;
        while Instant::now() < deadline {
            if let Some(msg) = self.recv_msg_timeout(Duration::from_millis(50))
                && let Some(out) = pred(msg)
            {
                return out;
            }
        }
        panic!("timed out waiting for ws event: {label}");
    }

    fn close_gracefully(mut self) {
        let payload = encode_close_payload(WS_CLOSE_NORMAL, "done");
        let _ = write_ws_frame(&mut self.stream, WsOpcode::Close, &payload, Some(self.mask));
        // Drain server Close echo (best-effort) so gateway finishes cleanly.
        let _ = self.recv_frame(Duration::from_millis(250));
    }
}

fn wait_for_tcp<F, T>(client: &mut DedicatedServerClient, label: &str, mut pred: F) -> T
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
    panic!("timed out waiting for tcp event: {label}");
}

fn send_http_healthz(addr: SocketAddr) -> Value {
    let mut stream = TcpStream::connect_timeout(&addr, TEST_TIMEOUT).expect("connect healthz");
    stream
        .set_read_timeout(Some(TEST_TIMEOUT))
        .expect("read timeout");
    let req = format!("GET /healthz HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).expect("write healthz");
    stream.flush().expect("flush healthz");

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read healthz");
    let end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("header terminator");
    serde_json::from_slice(&raw[end + 4..]).expect("parse healthz json")
}

fn collect_all_object_ids(value: &Value, out: &mut BTreeSet<u64>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if matches!(k.as_str(), "object_id" | "source_object_id")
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

fn assert_spectator_zero_hidden_leaks(
    spec: &SpectatorTableSnapshot,
    player_snaps: &[&RedactedTableSnapshot],
) {
    let json = serde_json::to_value(spec).expect("serialize SpectatorTableSnapshot");
    for forbidden_key in ["viewer_hand", "legal_actions", "library", "viewer_library"] {
        assert!(
            json.get(forbidden_key).is_none(),
            "spectator snapshot leaked forbidden field `{forbidden_key}`"
        );
    }

    let mut exposed_ids = BTreeSet::new();
    collect_all_object_ids(&json, &mut exposed_ids);

    for snap in player_snaps {
        for hidden in &snap.viewer_hand {
            assert!(
                !exposed_ids.contains(&hidden.object_id.0),
                "hidden hand card `{}` (id {}) leaked to spectator JSON",
                hidden.name,
                hidden.object_id.0
            );
            assert!(
                !spec.public_object_ids.contains(&hidden.object_id.0),
                "hidden hand card `{}` (id {}) leaked in public_object_ids",
                hidden.name,
                hidden.object_id.0
            );
        }
        assert_eq!(
            spec.seats[snap.viewer.0 as usize].hand_count,
            snap.viewer_hand.len(),
            "spectator hand_count mismatch for seat {}",
            snap.viewer.0
        );
    }
}

fn select_legal_command(
    actions: &[LegalActionSummary],
    want_land: bool,
    want_spell: bool,
) -> ClientCommand {
    if want_land
        && let Some(act) = actions
            .iter()
            .find(|a| matches!(a.command, ClientCommand::PlayLand { .. }))
    {
        return act.command.clone();
    }
    if want_spell
        && let Some(act) = actions.iter().find(|a| {
            matches!(
                a.command,
                ClientCommand::CastSpell { .. }
                    | ClientCommand::AutoTapAndCast { .. }
                    | ClientCommand::CastCommander { .. }
            )
        })
    {
        return act.command.clone();
    }
    if actions
        .iter()
        .any(|a| matches!(a.command, ClientCommand::PassPriority))
    {
        return ClientCommand::PassPriority;
    }
    actions
        .first()
        .map_or(ClientCommand::PassPriority, |a| a.command.clone())
}

#[derive(Default)]
struct MatchCounters {
    desktop_lands: usize,
    browser_lands: usize,
    desktop_spells: usize,
    browser_spells: usize,
    desktop_passes: usize,
    browser_passes: usize,
    turns_seen: BTreeSet<u32>,
    active_seats_seen: BTreeSet<u32>,
}

impl MatchCounters {
    fn record(&mut self, seat: usize, cmd: &ClientCommand) {
        let is_desktop = seat < 2;
        match cmd {
            ClientCommand::PlayLand { .. } => {
                if is_desktop {
                    self.desktop_lands += 1;
                } else {
                    self.browser_lands += 1;
                }
            }
            ClientCommand::CastSpell { .. }
            | ClientCommand::AutoTapAndCast { .. }
            | ClientCommand::CastCommander { .. } => {
                if is_desktop {
                    self.desktop_spells += 1;
                } else {
                    self.browser_spells += 1;
                }
            }
            ClientCommand::PassPriority => {
                if is_desktop {
                    self.desktop_passes += 1;
                } else {
                    self.browser_passes += 1;
                }
            }
            _ => {}
        }
    }
}

struct PodClients {
    p0: DedicatedServerClient,
    p1: DedicatedServerClient,
    p2: Option<BrowserWsClient>,
    p3: BrowserWsClient,
    spec: BrowserWsClient,
}

impl PodClients {
    fn send_command(&mut self, seat: usize, cmd: ClientCommand) {
        match seat {
            0 => self.p0.submit_command(cmd).expect("p0 submit cmd"),
            1 => self.p1.submit_command(cmd).expect("p1 submit cmd"),
            2 => self
                .p2
                .as_mut()
                .expect("p2 connected")
                .send(&DedicatedClientMsg::SubmitCommand { command: cmd }),
            3 => self
                .p3
                .send(&DedicatedClientMsg::SubmitCommand { command: cmd }),
            _ => panic!("invalid seat {seat}"),
        }
    }

    fn drain_all_snapshots(
        &mut self,
        snaps: &mut [RedactedTableSnapshot; 4],
        seqs: &mut [u64; 4],
        spec_snap: &mut SpectatorTableSnapshot,
        spec_seq: &mut u64,
    ) {
        for msg in self.p0.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } = msg
                && seq >= seqs[0]
            {
                seqs[0] = seq;
                snaps[0] = snapshot;
            }
        }
        for msg in self.p1.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } = msg
                && seq >= seqs[1]
            {
                seqs[1] = seq;
                snaps[1] = snapshot;
            }
        }
        if let Some(p2) = self.p2.as_mut() {
            for msg in p2.drain_events() {
                if let DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } = msg
                    && seq >= seqs[2]
                {
                    seqs[2] = seq;
                    snaps[2] = snapshot;
                }
            }
        }
        for msg in self.p3.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } = msg
                && seq >= seqs[3]
            {
                seqs[3] = seq;
                snaps[3] = snapshot;
            }
        }
        for msg in self.spec.drain_events() {
            if let DedicatedServerMsg::SpectatorSnapshot { seq, snapshot, .. } = msg
                && seq >= *spec_seq
            {
                *spec_seq = seq;
                *spec_snap = snapshot;
            }
        }
    }

    fn wait_for_seq_advance(
        &mut self,
        prev_seq: u64,
        snaps: &mut [RedactedTableSnapshot; 4],
        seqs: &mut [u64; 4],
        spec_snap: &mut SpectatorTableSnapshot,
        spec_seq: &mut u64,
    ) -> u64 {
        let p2_connected = self.p2.is_some();
        let deadline = Instant::now() + TEST_TIMEOUT;
        while Instant::now() < deadline {
            self.drain_all_snapshots(snaps, seqs, spec_snap, spec_seq);
            let p2_ready = !p2_connected || seqs[2] > prev_seq;
            if seqs[0] > prev_seq
                && seqs[1] > prev_seq
                && p2_ready
                && seqs[3] > prev_seq
                && *spec_seq > prev_seq
            {
                return seqs[0];
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("timed out advancing snapshot seq > {prev_seq}: seqs={seqs:?}, spec_seq={spec_seq}");
    }
}

#[test]
fn desktop_tcp_and_browser_ws_four_player_commander_crossplay_e2e() {
    // 1. Spawn real DedicatedCommanderServer TCP server + WsMultiplayerGateway WS relay on ephemeral ports.
    let server_cfg = DedicatedServerConfig {
        clock_tick_interval: Duration::from_millis(25),
        poll_interval: Duration::from_millis(2),
        ..DedicatedServerConfig::default()
    };
    let mut server = DedicatedCommanderServer::bind_with_config(localhost_ephemeral(), server_cfg)
        .expect("bind dedicated server");
    let tcp_addr = server.local_addr();

    let mut gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(localhost_ephemeral(), tcp_addr))
        .expect("bind ws gateway");
    let ws_addr = gw.local_addr();

    let health_initial = send_http_healthz(ws_addr);
    assert_eq!(health_initial["status"], "ok");
    assert_eq!(health_initial["upstream_tcp"], tcp_addr.to_string());
    assert_eq!(health_initial["active_ws_clients"], 0);

    // 2. Connect 2 Desktop TCP clients (Seats 0 & 1), 2 Browser WS clients (Seats 2 JSON & 3 Binary EFNT),
    //    and 1 Spectator WS client.
    let mut p0 = DedicatedServerClient::connect(tcp_addr).expect("connect desktop seat 0");
    let mut p1 = DedicatedServerClient::connect(tcp_addr).expect("connect desktop seat 1");
    let mut p2 = BrowserWsClient::connect(ws_addr, WsWireMode::JsonText, 2);
    let mut p3 = BrowserWsClient::connect(ws_addr, WsWireMode::BinaryEfnt, 3);
    let mut spec = BrowserWsClient::connect(ws_addr, WsWireMode::JsonText, 9);

    assert_eq!(gw.active_ws_clients(), 3);

    // 3. Desktop Seat 0 creates a password-protected 4-player Commander room.
    p0.create_room(CreateRoomRequest {
        name: "Crossplay Championship Pod".to_string(),
        format: FormatId::Commander,
        max_seats: 4,
        password: Some(ROOM_PASSWORD.to_string()),
        allow_spectators: true,
        chess_clock_secs: 120,
        creator_name: "DesktopAlice".to_string(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(72_004),
    })
    .expect("create room");

    let room_id = wait_for_tcp(&mut p0, "RoomCreated", |msg| match msg {
        DedicatedServerMsg::RoomCreated {
            room_id, seat: 0, ..
        } => Some(room_id),
        _ => None,
    });

    // Browser WS client discovers the password-protected room via ListRooms.
    p2.send(&DedicatedClientMsg::ListRooms);
    let rooms = p2.wait_for("RoomList", |msg| match msg {
        DedicatedServerMsg::RoomList { rooms } => Some(rooms),
        _ => None,
    });
    assert_eq!(rooms.len(), 1);
    assert_eq!(rooms[0].room_id, room_id);
    assert!(rooms[0].has_password);
    assert!(rooms[0].allow_spectators);
    assert_eq!(rooms[0].max_seats, 4);

    // Wrong password rejected on BOTH Desktop TCP and Browser WS transports.
    p1.join_room(
        room_id.clone(),
        "DesktopBob",
        Some("wrong-desktop-pass".to_string()),
        DeckId::BelobogCitadel,
        None,
    )
    .expect("bad desktop join");
    let tcp_pw_err = wait_for_tcp(&mut p1, "wrong password tcp", |msg| match msg {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(
        tcp_pw_err.to_ascii_lowercase().contains("password"),
        "expected password rejection over tcp, got: {tcp_pw_err}"
    );

    p2.send(&DedicatedClientMsg::JoinRoom {
        room_id: room_id.clone(),
        player_name: "BrowserCarol".to_string(),
        password: Some("wrong-browser-pass".to_string()),
        deck_id: DeckId::XianzhouLuofu,
        submitted_deck: None,
    });
    let ws_pw_err = p2.wait_for("wrong password ws", |msg| match msg {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(
        ws_pw_err.to_ascii_lowercase().contains("password"),
        "expected password rejection over ws, got: {ws_pw_err}"
    );

    // Correct password joins Seats 1 (TCP), 2 (WS JSON), and 3 (WS Binary EFNT).
    p1.join_room(
        room_id.clone(),
        "DesktopBob",
        Some(ROOM_PASSWORD.to_string()),
        DeckId::BelobogCitadel,
        None,
    )
    .expect("desktop p1 join");
    let p1_seat = wait_for_tcp(&mut p1, "p1 JoinedRoom", |msg| match msg {
        DedicatedServerMsg::JoinedRoom {
            room_id: r, seat, ..
        } if r == room_id => Some(seat),
        _ => None,
    });
    assert_eq!(p1_seat, 1);

    p2.send(&DedicatedClientMsg::JoinRoom {
        room_id: room_id.clone(),
        player_name: "BrowserCarol".to_string(),
        password: Some(ROOM_PASSWORD.to_string()),
        deck_id: DeckId::XianzhouLuofu,
        submitted_deck: None,
    });
    let (p2_seat, p2_reconnect_token) = p2.wait_for("p2 JoinedRoom", |msg| match msg {
        DedicatedServerMsg::JoinedRoom {
            room_id: r,
            seat,
            reconnect_token,
            ..
        } if r == room_id => Some((seat, reconnect_token)),
        _ => None,
    });
    assert_eq!(p2_seat, 2);

    p3.send(&DedicatedClientMsg::JoinRoom {
        room_id: room_id.clone(),
        player_name: "BrowserDave".to_string(),
        password: Some(ROOM_PASSWORD.to_string()),
        deck_id: DeckId::PenaconyReverie,
        submitted_deck: None,
    });
    let p3_seat = p3.wait_for("p3 JoinedRoom", |msg| match msg {
        DedicatedServerMsg::JoinedRoom {
            room_id: r, seat, ..
        } if r == room_id => Some(seat),
        _ => None,
    });
    assert_eq!(p3_seat, 3);

    // Spectator connects via Browser WS into the same room.
    spec.send(&DedicatedClientMsg::SpectateRoom {
        room_id: room_id.clone(),
        spectator_name: "WsObserver".to_string(),
    });
    let spec_id = spec.wait_for("SpectatingRoom", |msg| match msg {
        DedicatedServerMsg::SpectatingRoom {
            room_id: r,
            spectator_id,
            match_started,
            snapshot,
            ..
        } if r == room_id => {
            assert!(!match_started);
            assert!(snapshot.is_none());
            Some(spectator_id)
        }
        _ => None,
    });
    assert!(!spec_id.is_empty());

    // Verify lobby sync: Desktop Seat 0 and Browser Seat 3 both observe all 4 seats + 1 spectator.
    let p0_lobby_synced = wait_for_tcp(&mut p0, "p0 full lobby", |msg| match msg {
        DedicatedServerMsg::LobbyUpdated { lobby }
            if lobby.seats.len() == 4 && lobby.spectators.len() == 1 =>
        {
            Some(lobby)
        }
        _ => None,
    });
    assert_eq!(p0_lobby_synced.seats[0].player_name, "DesktopAlice");
    assert_eq!(p0_lobby_synced.seats[1].player_name, "DesktopBob");
    assert_eq!(p0_lobby_synced.seats[2].player_name, "BrowserCarol");
    assert_eq!(p0_lobby_synced.seats[3].player_name, "BrowserDave");
    assert_eq!(p0_lobby_synced.spectators[0].name, "WsObserver");

    let p3_lobby_synced = p3.wait_for("p3 full lobby", |msg| match msg {
        DedicatedServerMsg::LobbyUpdated { lobby }
            if lobby.seats.len() == 4 && lobby.spectators.len() == 1 =>
        {
            Some(lobby)
        }
        _ => None,
    });
    assert_eq!(p3_lobby_synced.seats.len(), 4);

    // 4. Rule-0 bracket configuration: non-admin Browser WS seat rejected; admin TCP seat propagates to all.
    let mut bracket_cfg = LobbyRulesetOverride::none();
    bracket_cfg.custom_label = Some(RULE0_BRACKET_LABEL.to_string());
    bracket_cfg.starting_life_override = Some(30);
    let _ = bracket_cfg
        .house_banned_cards
        .insert("Mana Crypt".to_string());

    p2.send(&DedicatedClientMsg::UpdateRule0Override {
        override_cfg: bracket_cfg.clone(),
    });
    let non_admin_err = p2.wait_for("non-admin rule0 rejected", |msg| match msg {
        DedicatedServerMsg::AdminActionRejected { reason } => Some(reason),
        _ => None,
    });
    assert!(
        non_admin_err.to_ascii_lowercase().contains("admin"),
        "expected admin rejection, got: {non_admin_err}"
    );

    p0.update_rule0(bracket_cfg).expect("admin update rule0");
    let expected_hash = wait_for_tcp(&mut p0, "p0 Rule0Updated", |msg| match msg {
        DedicatedServerMsg::Rule0Updated {
            effective_ruleset_hash,
            effective_ruleset,
            rule0_diffs,
            ..
        } => {
            assert_eq!(effective_ruleset.ruleset.starting_life, 30);
            assert!(
                rule0_diffs
                    .iter()
                    .any(|d| d.summary.contains(RULE0_BRACKET_LABEL)),
                "expected bracket label in rule0_diffs: {rule0_diffs:?}"
            );
            Some(effective_ruleset_hash)
        }
        _ => None,
    });

    let p1_hash = wait_for_tcp(&mut p1, "p1 Rule0Updated", |msg| match msg {
        DedicatedServerMsg::Rule0Updated {
            effective_ruleset_hash,
            effective_ruleset,
            ..
        } => {
            assert_eq!(effective_ruleset.ruleset.starting_life, 30);
            Some(effective_ruleset_hash)
        }
        _ => None,
    });
    assert_eq!(p1_hash, expected_hash);

    for ws_peer in [&mut p2, &mut p3, &mut spec] {
        let got_hash = ws_peer.wait_for("ws Rule0Updated", |msg| match msg {
            DedicatedServerMsg::Rule0Updated {
                effective_ruleset_hash,
                effective_ruleset,
                ..
            } => {
                assert_eq!(effective_ruleset.ruleset.starting_life, 30);
                Some(effective_ruleset_hash)
            }
            _ => None,
        });
        assert_eq!(got_hash, expected_hash);
    }

    // 5. Ready-up across Desktop TCP and Browser WS seats, then start match.
    p1.set_ready(true).expect("p1 ready");
    p2.send(&DedicatedClientMsg::SetReady { ready: true });
    p3.send(&DedicatedClientMsg::SetReady { ready: true });
    let all_peers_ready = wait_for_tcp(&mut p0, "peers ready", |msg| match msg {
        DedicatedServerMsg::LobbyUpdated { lobby }
            if lobby.seats.iter().skip(1).all(|s| s.ready) =>
        {
            Some(true)
        }
        _ => None,
    });
    assert!(all_peers_ready);

    p0.start_match().expect("admin start match");

    let (seq0, s0_start) = wait_for_tcp(&mut p0, "p0 MatchStarted", |msg| match msg {
        DedicatedServerMsg::MatchStarted {
            seat: 0,
            seq,
            snapshot,
            ..
        } => Some((seq, snapshot)),
        _ => None,
    });
    let (seq1, s1_start) = wait_for_tcp(&mut p1, "p1 MatchStarted", |msg| match msg {
        DedicatedServerMsg::MatchStarted {
            seat: 1,
            seq,
            snapshot,
            ..
        } => Some((seq, snapshot)),
        _ => None,
    });
    let (_seq2_init, s2_start) = p2.wait_for("p2 MatchStarted", |msg| match msg {
        DedicatedServerMsg::MatchStarted {
            seat: 2,
            seq,
            snapshot,
            ..
        } => Some((seq, snapshot)),
        _ => None,
    });
    let (seq3, s3_start) = p3.wait_for("p3 MatchStarted", |msg| match msg {
        DedicatedServerMsg::MatchStarted {
            seat: 3,
            seq,
            snapshot,
            ..
        } => Some((seq, snapshot)),
        _ => None,
    });
    let (mut spec_seq, mut spec_snap) = spec.wait_for("SpectatorMatchStarted", |msg| match msg {
        DedicatedServerMsg::SpectatorMatchStarted { seq, snapshot, .. } => Some((seq, snapshot)),
        _ => None,
    });

    for (idx, snap) in [&s0_start, &s1_start, &s2_start, &s3_start]
        .into_iter()
        .enumerate()
    {
        assert_eq!(snap.seats[idx].life, 30);
        assert_eq!(snap.session_phase, SessionPhase::Mulligan);
        assert_eq!(snap.viewer_hand.len(), 7);
    }
    assert_spectator_zero_hidden_leaks(&spec_snap, &[&s0_start, &s1_start, &s2_start, &s3_start]);

    // Spectator WS client must be rejected if it tries to submit a gameplay command.
    spec.send(&DedicatedClientMsg::SubmitCommand {
        command: ClientCommand::PassPriority,
    });
    spec.wait_for("spectator command rejected", |msg| match msg {
        DedicatedServerMsg::CommandRejected { .. } => Some(()),
        _ => None,
    });

    // 6. Mulligan phase: Browser Seat 2 takes 1 free London mulligan, then all 4 seats keep 7.
    p2.send(&DedicatedClientMsg::SubmitCommand {
        command: ClientCommand::Mulligan,
    });
    let (mull_seq, p2_after_mull) = p2.wait_for("p2 free mulligan", |msg| match msg {
        DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. }
            if snapshot.seats[2].mulligans_taken == 1 =>
        {
            Some((seq, snapshot))
        }
        _ => None,
    });
    assert_eq!(p2_after_mull.seats[2].awaiting_bottom_count, 0);
    assert_eq!(p2_after_mull.viewer_hand.len(), 7);
    let seq2 = mull_seq;

    let mut pod = PodClients {
        p0,
        p1,
        p2: Some(p2),
        p3,
        spec,
    };
    let mut snaps = [s0_start, s1_start, p2_after_mull, s3_start];
    let mut seqs = [seq0, seq1, seq2, seq3];

    for seat in 0..4 {
        pod.send_command(
            seat,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        );
    }

    let deadline = Instant::now() + TEST_TIMEOUT;
    while Instant::now() < deadline {
        pod.drain_all_snapshots(&mut snaps, &mut seqs, &mut spec_snap, &mut spec_seq);
        if snaps
            .iter()
            .all(|s| s.session_phase == SessionPhase::ActiveGame)
            && spec_snap.session_phase == SessionPhase::ActiveGame
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    for (idx, snap) in snaps.iter().enumerate() {
        assert_eq!(
            snap.session_phase,
            SessionPhase::ActiveGame,
            "seat {idx} did not reach ActiveGame"
        );
    }
    assert_spectator_zero_hidden_leaks(&spec_snap, &[&snaps[0], &snaps[1], &snaps[2], &snaps[3]]);

    // 7. Drive real turn progression across Desktop TCP (Seats 0 & 1) and Browser WS (Seats 2 & 3)
    //    exercising PlayLand, CastSpell/AutoTapAndCast (when affordable), and PassPriority.
    let mut counters = MatchCounters::default();
    let mut current_seq = seqs[0].max(seqs[1]).max(seqs[2]).max(seqs[3]);
    for _step in 0..160 {
        pod.drain_all_snapshots(&mut snaps, &mut seqs, &mut spec_snap, &mut spec_seq);
        let active_seat = snaps[0].active_player.0;
        let turn_num = snaps[0].turn_number;
        let _ = counters.turns_seen.insert(turn_num);
        let _ = counters.active_seats_seen.insert(active_seat);

        let all_seats_cycled = counters.active_seats_seen.len() == 4;
        let both_platforms_played_land = counters.desktop_lands >= 1 && counters.browser_lands >= 1;
        let enough_passes = counters.desktop_passes >= 2 && counters.browser_passes >= 2;
        let saw_spell = counters.desktop_spells + counters.browser_spells >= 1;
        if all_seats_cycled
            && both_platforms_played_land
            && enough_passes
            && (saw_spell || turn_num >= 8)
        {
            break;
        }

        let Some(prio_player) = snaps[0].priority_player else {
            break;
        };
        let prio_seat = prio_player.0 as usize;
        let want_land = if prio_seat < 2 {
            counters.desktop_lands < 2
        } else {
            counters.browser_lands < 2
        };
        let cmd = select_legal_command(&snaps[prio_seat].legal_actions, want_land, true);
        counters.record(prio_seat, &cmd);
        pod.send_command(prio_seat, cmd);
        current_seq = pod.wait_for_seq_advance(
            current_seq,
            &mut snaps,
            &mut seqs,
            &mut spec_snap,
            &mut spec_seq,
        );
        assert_spectator_zero_hidden_leaks(
            &spec_snap,
            &[&snaps[0], &snaps[1], &snaps[2], &snaps[3]],
        );
    }

    assert_eq!(
        counters.active_seats_seen.len(),
        4,
        "expected turns across all 4 seats (Desktop 0,1 + Browser 2,3), saw {:?}",
        counters.active_seats_seen
    );
    assert!(
        counters.desktop_lands >= 1,
        "expected Desktop TCP seat to execute PlayLand"
    );
    assert!(
        counters.browser_lands >= 1,
        "expected Browser WS seat to execute PlayLand"
    );
    assert!(
        counters.desktop_passes >= 1 && counters.browser_passes >= 1,
        "expected PassPriority from both Desktop and Browser seats"
    );
    assert!(
        counters.desktop_spells + counters.browser_spells >= 1 || counters.turns_seen.len() >= 5,
        "expected CastSpell/AutoTapAndCast or >= 5 turns progressed, got spells={}+{}, turns={:?}",
        counters.desktop_spells,
        counters.browser_spells,
        counters.turns_seen
    );

    // 8. Disconnect Browser WS Seat 2 mid-game, verify PeerDisconnected, advance match state,
    //    verify wrong reconnect token rejected, then reconnect Seat 2 over a fresh WS connection.
    let offline_p2 = pod.p2.take().expect("p2 present");
    offline_p2.close_gracefully();

    let dc_seat_tcp = wait_for_tcp(&mut pod.p0, "PeerDisconnected tcp", |msg| match msg {
        DedicatedServerMsg::PeerDisconnected { seat, .. } => Some(seat),
        _ => None,
    });
    assert_eq!(dc_seat_tcp, 2);

    let dc_seat_ws = pod.p3.wait_for("PeerDisconnected ws", |msg| match msg {
        DedicatedServerMsg::PeerDisconnected { seat, .. } => Some(seat),
        _ => None,
    });
    assert_eq!(dc_seat_ws, 2);

    // Ensure Seat 2 has dropped from gateway active WS counter (Seats 3 + Spectator remain).
    let wait_dc = Instant::now() + TEST_TIMEOUT;
    while gw.active_ws_clients() != 2 && Instant::now() < wait_dc {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(gw.active_ws_clients(), 2);

    // Advance game state while Seat 2 is offline so missed_log is guaranteed non-empty.
    pod.drain_all_snapshots(&mut snaps, &mut seqs, &mut spec_snap, &mut spec_seq);
    if let Some(prio_player) = snaps[0].priority_player {
        let holder = prio_player.0 as usize;
        if holder != 2 {
            pod.send_command(holder, ClientCommand::PassPriority);
            current_seq = pod.wait_for_seq_advance(
                current_seq,
                &mut snaps,
                &mut seqs,
                &mut spec_snap,
                &mut spec_seq,
            );
        }
    }
    // Also record a desktop emote while Seat 2 is offline so missed activity is unmistakable.
    pod.send_command(
        0,
        ClientCommand::ChatEmote {
            emote_id: "brb".to_string(),
            message: "Waiting on BrowserCarol reconnect".to_string(),
        },
    );
    current_seq = pod.wait_for_seq_advance(
        current_seq,
        &mut snaps,
        &mut seqs,
        &mut spec_snap,
        &mut spec_seq,
    );

    // Wrong reconnect token over Browser WS must be rejected.
    let mut bad_ws = BrowserWsClient::connect(ws_addr, WsWireMode::JsonText, 22);
    bad_ws.send(&DedicatedClientMsg::ReconnectRoom {
        room_id: room_id.clone(),
        seat: 2,
        token: "forged-ws-token-9999".to_string(),
    });
    let bad_tok_err = bad_ws.wait_for("wrong reconnect token ws", |msg| match msg {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(
        bad_tok_err.to_ascii_lowercase().contains("token"),
        "expected invalid token error, got: {bad_tok_err}"
    );
    bad_ws.close_gracefully();

    // Valid Browser WS reconnect restores Seat 2 with full authoritative snapshot + missed_log.
    let mut p2_reconnected = BrowserWsClient::connect(ws_addr, WsWireMode::JsonText, 23);
    p2_reconnected.send(&DedicatedClientMsg::ReconnectRoom {
        room_id: room_id.clone(),
        seat: 2,
        token: p2_reconnect_token,
    });
    let (re_seq, re_snap, missed_log) =
        p2_reconnected.wait_for("ReconnectedRoom ws", |msg| match msg {
            DedicatedServerMsg::ReconnectedRoom {
                room_id: r,
                seat: 2,
                match_started: true,
                snapshot: Some(snapshot),
                missed_log,
                last_seq,
                ..
            } if r == room_id => Some((last_seq, snapshot, missed_log)),
            _ => None,
        });
    assert_eq!(re_snap.viewer_hand.len(), re_snap.seats[2].hand_count);
    assert_eq!(re_seq, current_seq);
    assert!(
        !missed_log.is_empty(),
        "expected non-empty missed_log on Browser WS reconnect catchup"
    );

    let re_peer_tcp = wait_for_tcp(&mut pod.p0, "PeerReconnected tcp", |msg| match msg {
        DedicatedServerMsg::PeerReconnected { seat, .. } => Some(seat),
        _ => None,
    });
    assert_eq!(re_peer_tcp, 2);

    pod.p2 = Some(p2_reconnected);
    seqs[2] = re_seq;
    snaps[2] = re_snap;

    // 9. Verify state-digest equality across ALL 4 seats + Spectator + authoritative .efreplay export.
    // A periodic server tick (e.g. smart auto-pass right after reconnect) can advance all sockets
    // past the digest captured by RequestReplay before all 5 sockets drain it simultaneously.
    // Retry replay capture (up to 3 rounds) only after verifying every earlier replay export is valid.
    let mut converged_digest = None;
    for _attempt in 0..3 {
        pod.drain_all_snapshots(&mut snaps, &mut seqs, &mut spec_snap, &mut spec_seq);
        pod.p0.request_replay().expect("request replay");
        let (jsonl, record_count, final_digest) =
            wait_for_tcp(&mut pod.p0, "ReplayExport", |msg| match msg {
                DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } if seq >= seqs[0] => {
                    seqs[0] = seq;
                    snaps[0] = snapshot;
                    None
                }
                DedicatedServerMsg::ReplayExport {
                    jsonl,
                    record_count,
                    final_digest,
                    ..
                } => Some((jsonl, record_count, final_digest)),
                _ => None,
            });
        let verified = verify_efreplay_jsonl(&jsonl).expect("verify efreplay jsonl");
        assert!(
            verified.verified,
            "replay verification failed: {verified:?}"
        );
        assert_eq!(verified.commands_replayed, record_count);
        assert_eq!(verified.actual_final_digest, final_digest);
        assert_eq!(verified.expected_final_digest, final_digest);

        let sync_deadline = Instant::now() + TEST_TIMEOUT;
        while Instant::now() < sync_deadline {
            pod.drain_all_snapshots(&mut snaps, &mut seqs, &mut spec_snap, &mut spec_seq);
            if snaps.iter().all(|s| s.replay_digest == final_digest)
                && spec_snap.replay_digest == final_digest
            {
                converged_digest = Some(final_digest);
                break;
            }
            // If every socket has already moved together onto a newer digest, re-fetch replay
            // and verify the fresh authoritative export matches.
            let target = snaps[0].replay_digest;
            if target != final_digest
                && snaps.iter().all(|s| s.replay_digest == target)
                && spec_snap.replay_digest == target
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if converged_digest.is_some() {
            break;
        }
    }
    let final_digest =
        converged_digest.expect("all seats and spectator failed to converge on replay_digest");

    for (idx, snap) in snaps.iter().enumerate() {
        assert_eq!(
            snap.replay_digest, final_digest,
            "seat {idx} replay_digest diverged from authoritative server digest"
        );
    }
    assert_eq!(
        spec_snap.replay_digest, final_digest,
        "spectator replay_digest diverged from authoritative server digest"
    );
    assert_spectator_zero_hidden_leaks(&spec_snap, &[&snaps[0], &snaps[1], &snaps[2], &snaps[3]]);

    // Confirm reconnected Browser WS Seat 2 retains bound_seat=2 inside the gateway relay
    // by sending a post-reconnect emote observed by Desktop Seat 0.
    current_seq = seqs[0];
    pod.send_command(
        2,
        ClientCommand::ChatEmote {
            emote_id: "back".to_string(),
            message: "BrowserCarol back in sync!".to_string(),
        },
    );
    current_seq = pod.wait_for_seq_advance(
        current_seq,
        &mut snaps,
        &mut seqs,
        &mut spec_snap,
        &mut spec_seq,
    );
    assert!(
        snaps[0]
            .recent_emotes
            .iter()
            .any(|e| e.seat.0 == 2 && e.message == "BrowserCarol back in sync!"),
        "post-reconnect emote from Browser WS Seat 2 missing on Desktop Seat 0"
    );
    let _ = current_seq;

    // 10. Clean shutdown of all Browser WS clients, Desktop TCP clients, gateway, and server.
    pod.p2.take().expect("p2").close_gracefully();
    pod.p3.close_gracefully();
    pod.spec.close_gracefully();
    pod.p0.disconnect();
    pod.p1.disconnect();

    let wait_zero = Instant::now() + TEST_TIMEOUT;
    while gw.active_ws_clients() != 0 && Instant::now() < wait_zero {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(gw.active_ws_clients(), 0);

    let health_final = send_http_healthz(ws_addr);
    assert_eq!(health_final["active_ws_clients"], 0);

    gw.shutdown();
    server.shutdown();
    assert!(!gw.is_running());
}

#[test]
fn server_autopass_no_moves_per_seat_desktop_and_browser_ws_e2e() {
    let server_cfg = DedicatedServerConfig {
        clock_tick_interval: Duration::from_millis(25),
        poll_interval: Duration::from_millis(2),
        ..DedicatedServerConfig::default()
    };
    let mut server = DedicatedCommanderServer::bind_with_config(localhost_ephemeral(), server_cfg)
        .expect("bind dedicated server");
    let tcp_addr = server.local_addr();

    let mut gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(localhost_ephemeral(), tcp_addr))
        .expect("bind ws gateway");
    let ws_addr = gw.local_addr();

    let mut p0 = DedicatedServerClient::connect(tcp_addr).expect("connect desktop seat 0");
    let mut p1 = DedicatedServerClient::connect(tcp_addr).expect("connect desktop seat 1");
    let mut p2 = BrowserWsClient::connect(ws_addr, WsWireMode::JsonText, 42);

    p0.create_room(CreateRoomRequest {
        name: "Smart Auto-Pass Pod".to_string(),
        format: FormatId::Commander,
        max_seats: 3,
        password: None,
        allow_spectators: false,
        chess_clock_secs: 0,
        creator_name: "DesktopZero".to_string(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(73_001),
    })
    .expect("create room");

    let (room_id, created_lobby) = wait_for_tcp(&mut p0, "RoomCreated", |msg| match msg {
        DedicatedServerMsg::RoomCreated {
            room_id,
            seat: 0,
            lobby,
            ..
        } => Some((room_id, lobby)),
        _ => None,
    });
    assert!(
        created_lobby.seats[0].auto_pass_no_moves,
        "new seat must default to auto_pass_no_moves = true"
    );

    p1.join_room(
        room_id.clone(),
        "DesktopOne",
        None,
        DeckId::BelobogCitadel,
        None,
    )
    .expect("p1 join");
    wait_for_tcp(&mut p1, "JoinedRoom p1", |msg| match msg {
        DedicatedServerMsg::JoinedRoom { seat: 1, .. } => Some(()),
        _ => None,
    });

    p2.send(&DedicatedClientMsg::JoinRoom {
        room_id: room_id.clone(),
        player_name: "BrowserTwo".to_string(),
        password: None,
        deck_id: DeckId::XianzhouLuofu,
        submitted_deck: None,
    });
    let joined_p2_lobby = p2.wait_for("JoinedRoom p2", |msg| match msg {
        DedicatedServerMsg::JoinedRoom { seat: 2, lobby, .. } => Some(lobby),
        _ => None,
    });
    assert_eq!(joined_p2_lobby.seats.len(), 3);
    assert!(
        joined_p2_lobby.seats.iter().all(|s| s.auto_pass_no_moves),
        "all seats must default to auto_pass_no_moves = true"
    );

    // Seat 1 is a manual-priority control seat so priority can cleanly stop on Browser WS Seat 2
    // whenever it has a legal move (or when Seat 0 auto-passes).
    p0.start_match().expect("start match");
    wait_for_tcp(&mut p0, "MatchStarted p0", |msg| match msg {
        DedicatedServerMsg::MatchStarted { .. } => Some(()),
        _ => None,
    });
    wait_for_tcp(&mut p1, "MatchStarted p1", |msg| match msg {
        DedicatedServerMsg::MatchStarted { .. } => Some(()),
        _ => None,
    });
    p2.wait_for("MatchStarted p2", |msg| match msg {
        DedicatedServerMsg::MatchStarted { .. } => Some(()),
        _ => None,
    });

    // Keep all 3 opening hands.
    p0.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("p0 keep");
    p1.submit_command(ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    })
    .expect("p1 keep");
    p2.send(&DedicatedClientMsg::SubmitCommand {
        command: ClientCommand::KeepHand {
            bottom_card_ids: Vec::new(),
        },
    });

    // Wait until ActiveGame starts and at least Seat 0 plays its turn-1 land (leaving Seat 0
    // with zero remaining meaningful moves during its own turn or non-active steps).
    let mut s0_snap = wait_for_tcp(&mut p0, "ActiveGame p0", |msg| match msg {
        DedicatedServerMsg::PlayerSnapshot {
            snapshot,
            auto_pass_no_moves,
            ..
        } if snapshot.session_phase == SessionPhase::ActiveGame => {
            assert!(
                auto_pass_no_moves.iter().any(|&(s, e)| s == 0 && e),
                "expected auto_pass_no_moves=true in PlayerSnapshot"
            );
            Some(snapshot)
        }
        _ => None,
    });
    let mut s1_snap = wait_for_tcp(&mut p1, "ActiveGame p1", |msg| match msg {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
            if snapshot.session_phase == SessionPhase::ActiveGame =>
        {
            Some(snapshot)
        }
        _ => None,
    });
    let mut s2_snap = p2.wait_for("ActiveGame p2", |msg| match msg {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
            if snapshot.session_phase == SessionPhase::ActiveGame =>
        {
            Some(snapshot)
        }
        _ => None,
    });

    // Play a land on Seat 0 if available; then Seat 0 should auto-pass priority cleanly when
    // no moves remain, while Browser WS Seat 2 (holding a playable land on its turn!) stops
    // and receives normal priority to act.
    let mut saw_p0_auto_pass = false;
    let mut p2_stopped_with_legal_move = false;
    let deadline = Instant::now() + TEST_TIMEOUT;
    while Instant::now() < deadline && !(saw_p0_auto_pass && p2_stopped_with_legal_move) {
        for msg in p0.drain_events() {
            match msg {
                DedicatedServerMsg::AutoPassNoMovesApplied {
                    seat: 0, passes, ..
                } if passes > 0 => {
                    saw_p0_auto_pass = true;
                }
                DedicatedServerMsg::PlayerSnapshot { snapshot, .. } => s0_snap = snapshot,
                _ => {}
            }
        }
        for msg in p1.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { snapshot, .. } = msg {
                s1_snap = snapshot;
            }
        }
        for msg in p2.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { snapshot, .. } = msg {
                s2_snap = snapshot;
            }
        }

        if let Some(holder) = s0_snap.priority_player {
            match holder.0 {
                0 => {
                    if let Some(action) = s0_snap
                        .legal_actions
                        .iter()
                        .find(|a| a.action_kind == "play_land")
                    {
                        p0.submit_command(action.command.clone())
                            .expect("p0 play land");
                    } else {
                        p0.submit_command(ClientCommand::PassPriority)
                            .expect("p0 pass");
                    }
                }
                1 => {
                    if let Some(action) = s1_snap
                        .legal_actions
                        .iter()
                        .find(|a| a.action_kind == "play_land")
                    {
                        p1.submit_command(action.command.clone())
                            .expect("p1 play land");
                    } else {
                        p1.submit_command(ClientCommand::PassPriority)
                            .expect("p1 pass");
                    }
                }
                2 => {
                    if let Some(action) = s2_snap
                        .legal_actions
                        .iter()
                        .find(|a| a.action_kind == "play_land")
                    {
                        p2_stopped_with_legal_move = true;
                        p2.send(&DedicatedClientMsg::SubmitCommand {
                            command: action.command.clone(),
                        });
                    } else {
                        p2.send(&DedicatedClientMsg::SubmitCommand {
                            command: ClientCommand::PassPriority,
                        });
                    }
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }

    assert!(
        saw_p0_auto_pass,
        "expected Desktop TCP Seat 0 (auto_pass_no_moves=true, no legal moves) to emit AutoPassNoMovesApplied"
    );
    assert!(
        p2_stopped_with_legal_move,
        "expected Browser WS Seat 2 (holding a playable land) to stop and receive normal priority"
    );

    // Now disable auto_pass_no_moves strictly for Desktop TCP Seat 0 and verify:
    // 1. LobbyUpdated and PlayerSnapshot expose auto_pass_no_moves = false for seat 0 only.
    // 2. Seat 0 stops auto-passing (no new AutoPassNoMovesApplied for seat 0!).
    p0.set_auto_pass_no_moves(false)
        .expect("disable auto-pass seat 0");
    let updated_lobby = wait_for_tcp(&mut p0, "LobbyUpdated auto-pass off", |msg| match msg {
        DedicatedServerMsg::LobbyUpdated { lobby }
            if lobby
                .seats
                .iter()
                .any(|s| s.seat == 0 && !s.auto_pass_no_moves) =>
        {
            Some(lobby)
        }
        _ => None,
    });
    assert!(
        updated_lobby
            .seats
            .iter()
            .any(|s| s.seat == 2 && s.auto_pass_no_moves),
        "disabling auto_pass_no_moves on seat 0 must NOT affect Browser WS seat 2"
    );

    // Drain any earlier events, then wait for priority to return to Seat 0 or step forward
    // on Seat 1/2 and assert Seat 0 emits ZERO AutoPassNoMovesApplied events!
    let _ = p0.drain_events();
    let observe_until = Instant::now() + Duration::from_millis(200);
    let mut seat0_auto_passed_while_disabled = false;
    while Instant::now() < observe_until {
        for msg in p0.drain_events() {
            if let DedicatedServerMsg::AutoPassNoMovesApplied { seat: 0, .. } = msg {
                seat0_auto_passed_while_disabled = true;
            }
            if let DedicatedServerMsg::PlayerSnapshot {
                auto_pass_no_moves, ..
            } = msg
            {
                assert!(
                    auto_pass_no_moves.iter().any(|&(s, e)| s == 0 && !e),
                    "seat 0 auto_pass_no_moves must remain false in PlayerSnapshot"
                );
                assert!(
                    auto_pass_no_moves.iter().any(|&(s, e)| s == 2 && e),
                    "seat 2 auto_pass_no_moves must remain true in PlayerSnapshot"
                );
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        !seat0_auto_passed_while_disabled,
        "Seat 0 must NOT auto-pass when SetAutoPassNoMoves {{ enabled: false }} is active"
    );

    p2.close_gracefully();
    p0.disconnect();
    p1.disconnect();
    gw.shutdown();
    server.shutdown();
}
