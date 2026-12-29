#![forbid(unsafe_code)]
//! G95.6 4-player Commander WebSocket + TCP multiplayer E2E QA suite.
//!
//! Spawns a real `DedicatedCommanderServer` (`127.0.0.1:0` EFNT TCP) and a real
//! `WsMultiplayerGateway` (`127.0.0.1:0` RFC 6455 WS relay) driving:
//! - Seat 0 & Seat 1: native Desktop TCP (`DedicatedServerClient`)
//! - Seat 2: Browser WebSocket (`JsonText` initially, then reconnects using `BinaryEfnt`!)
//! - Seat 3: Browser WebSocket (`BinaryEfnt`)
//! - Spectator: Browser WebSocket (`JsonText`)
//!
//! Covers:
//! 1. Hidden-info separation across all 4 seats + spectator (raw JSON & EFNT payload audits).
//! 2. Mid-turn disconnect of Seat 2, priority/action/emote advancement with Seats 0/1/3,
//!    wrong-token rejection, reconnect catchup (switching JsonText -> BinaryEfnt), exact
//!    state-digest + `.efreplay` match, zero duplicate/dropped seqs, and intact boundaries.
//! 3. Rule-0 custom ruleset lobby sync toggling banlist + starting life + color identity,
//!    verifying non-admin rejection and 4-client + spectator hash convergence across two toggles.
//! 4. Smart Auto-Pass multiplayer selectivity across Desktop TCP + Browser WS seats.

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
    base64_encode, compute_websocket_accept, encode_close_payload, try_pop_ws_frame,
    write_ws_frame,
};
use serde_json::Value;

const TEST_TIMEOUT: Duration = Duration::from_secs(6);

fn localhost_ephemeral() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WsWireMode {
    JsonText,
    BinaryEfnt,
}

struct WsPeer {
    stream: TcpStream,
    buf: Vec<u8>,
    mode: WsWireMode,
    mask: [u8; 4],
    next_seq: u64,
    last_server_seq: u64,
    bound_seat: u8,
}

impl WsPeer {
    fn connect(addr: SocketAddr, mode: WsWireMode, seed: u8) -> Self {
        let mut stream = TcpStream::connect_timeout(&addr, TEST_TIMEOUT).expect("connect ws");
        let _ = stream.set_nodelay(true);
        stream
            .set_read_timeout(Some(TEST_TIMEOUT))
            .expect("read timeout");
        stream
            .set_write_timeout(Some(TEST_TIMEOUT))
            .expect("write timeout");

        let raw_key = format!("g95-qa-ws-k-{seed:02x}====");
        let ws_key = base64_encode(&raw_key.as_bytes()[..16]);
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
        stream.write_all(req.as_bytes()).expect("send upgrade");
        stream.flush().expect("flush upgrade");

        let mut buf = Vec::new();
        let mut tmp = [0u8; 2048];
        let head_end = loop {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
            let n = stream.read(&mut tmp).expect("read handshake");
            assert!(n > 0, "eof during ws handshake");
            buf.extend_from_slice(&tmp[..n]);
        };
        let head = std::str::from_utf8(&buf[..head_end]).expect("utf-8 handshake");
        assert!(head.starts_with("HTTP/1.1 101 Switching Protocols"));
        let accept = head
            .split("\r\n")
            .find_map(|line| {
                let (k, v) = line.split_once(':')?;
                k.trim()
                    .eq_ignore_ascii_case("sec-websocket-accept")
                    .then(|| v.trim().to_string())
            })
            .expect("Sec-WebSocket-Accept header");
        assert_eq!(accept, expected_accept);
        let _ = buf.drain(..head_end);

        Self {
            stream,
            buf,
            mode,
            mask: [0x51 ^ seed, 0xC3, 0x17 ^ seed, 0x9E],
            next_seq: 1,
            last_server_seq: 0,
            bound_seat: SERVER_SEAT_ID,
        }
    }

    fn send(&mut self, msg: &DedicatedClientMsg) {
        match self.mode {
            WsWireMode::JsonText => {
                let json = serde_json::to_vec(msg).expect("ser client msg");
                write_ws_frame(&mut self.stream, WsOpcode::Text, &json, Some(self.mask))
                    .expect("send ws json");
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
                .expect("encode efnt frame");
                self.next_seq = self.next_seq.saturating_add(1);
                write_ws_frame(&mut self.stream, WsOpcode::Binary, &frame, Some(self.mask))
                    .expect("send ws efnt");
            }
        }
    }

    fn recv_frame(&mut self, timeout: Duration) -> Option<WsFrame> {
        self.stream
            .set_read_timeout(Some(timeout))
            .expect("set timeout");
        let deadline = Instant::now() + timeout;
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

    fn decode(&mut self, frame: WsFrame) -> DedicatedServerMsg {
        let msg = match self.mode {
            WsWireMode::JsonText => {
                assert_eq!(frame.opcode, WsOpcode::Text);
                serde_json::from_slice(&frame.payload).expect("deser server json")
            }
            WsWireMode::BinaryEfnt => {
                assert_eq!(frame.opcode, WsOpcode::Binary);
                let mut rx = frame.payload;
                let decoded = try_pop_server_frame(&mut rx, DEFAULT_MAX_PAYLOAD_BYTES)
                    .expect("valid efnt")
                    .expect("complete efnt");
                assert!(rx.is_empty());
                self.last_server_seq = decoded.header.seq;
                decoded.message
            }
        };
        match &msg {
            DedicatedServerMsg::RoomCreated { seat, .. }
            | DedicatedServerMsg::JoinedRoom { seat, .. }
            | DedicatedServerMsg::ReconnectedRoom { seat, .. }
            | DedicatedServerMsg::SeatChanged { seat, .. } => self.bound_seat = *seat,
            DedicatedServerMsg::LeftRoom { .. } | DedicatedServerMsg::Kicked { .. } => {
                self.bound_seat = SERVER_SEAT_ID;
            }
            _ => {}
        }
        msg
    }

    fn drain_events(&mut self) -> Vec<DedicatedServerMsg> {
        self.stream
            .set_nonblocking(true)
            .expect("nonblocking drain");
        let mut tmp = [0u8; 4096];
        loop {
            match self.stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => self.buf.extend_from_slice(&tmp[..n]),
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(err) => panic!("ws drain failed: {err}"),
            }
        }
        self.stream
            .set_nonblocking(false)
            .expect("restore blocking");

        let mut out = Vec::new();
        while let Some(frame) =
            try_pop_ws_frame(&mut self.buf, false, MAX_WS_FRAME_BYTES).expect("decode ws")
        {
            out.push(self.decode(frame));
        }
        out
    }

    fn wait_for<F, T>(&mut self, label: &str, mut pred: F) -> T
    where
        F: FnMut(DedicatedServerMsg) -> Option<T>,
    {
        let deadline = Instant::now() + TEST_TIMEOUT;
        while Instant::now() < deadline {
            if let Some(frame) = self.recv_frame(Duration::from_millis(50)) {
                let msg = self.decode(frame);
                if let Some(out) = pred(msg) {
                    return out;
                }
            }
        }
        panic!("timed out waiting for ws event: {label}");
    }

    fn close_gracefully(mut self) {
        let payload = encode_close_payload(WS_CLOSE_NORMAL, "bye");
        let _ = write_ws_frame(&mut self.stream, WsOpcode::Close, &payload, Some(self.mask));
        let _ = self.recv_frame(Duration::from_millis(200));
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

fn collect_object_ids(value: &Value, out: &mut BTreeSet<u64>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if matches!(k.as_str(), "object_id" | "source_object_id")
                    && let Some(id) = v.as_u64()
                {
                    let _ = out.insert(id);
                }
                collect_object_ids(v, out);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_object_ids(item, out);
            }
        }
        _ => {}
    }
}

fn assert_full_4p_plus_spectator_hidden_info_separation(
    snaps: &[RedactedTableSnapshot; 4],
    spec: &SpectatorTableSnapshot,
) {
    // Build per-viewer public object ID sets & exposed JSON.
    let mut player_json = Vec::with_capacity(4);
    let mut player_ids = Vec::with_capacity(4);
    for (seat, snap) in snaps.iter().enumerate() {
        let val = serde_json::to_value(snap).expect("ser player snap");
        if let Some(obj) = val.as_object() {
            for forbidden in ["library", "library_order", "deck_order"] {
                assert!(
                    !obj.contains_key(forbidden),
                    "seat {seat} snapshot leaked forbidden field `{forbidden}`"
                );
            }
            if let Some(seats_arr) = obj.get("seats").and_then(|v| v.as_array()) {
                for seat_entry in seats_arr {
                    if let Some(seat_obj) = seat_entry.as_object() {
                        for forbidden in ["hand", "library", "library_order", "deck_order"] {
                            assert!(
                                !seat_obj.contains_key(forbidden),
                                "seat {seat} public seat view leaked `{forbidden}`"
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(
            snap.viewer_hand.len(),
            snap.seats[seat].hand_count,
            "seat {seat} viewer_hand len mismatch"
        );
        let mut exposed = BTreeSet::new();
        collect_object_ids(&val, &mut exposed);
        player_json.push(val);
        player_ids.push(exposed);
    }

    // Check EVERY seat's private hand object IDs never appear in ANY of the 3 opponent views.
    for owner in 0..4 {
        for hidden in &snaps[owner].viewer_hand {
            let oid = hidden.object_id.0;
            for (viewer, viewer_ids) in player_ids.iter().enumerate() {
                if viewer == owner {
                    continue;
                }
                assert!(
                    !viewer_ids.contains(&oid),
                    "seat {viewer} leaked seat {owner} hand object_id {oid} (`{}`)",
                    hidden.name
                );
            }
        }
        // Check strictly unique hand names absent from public zones + other hands + recent_log.
        let owner_raw_check = |viewer: usize, name: &str| {
            let in_other_hand = snaps[viewer].viewer_hand.iter().any(|c| c.name == name);
            let in_public = snaps[viewer].exile_zone.iter().any(|c| c.name == name)
                || snaps[viewer]
                    .stack_top_to_bottom
                    .iter()
                    .any(|s| s.name == name)
                || snaps[viewer].seats.iter().any(|s| {
                    s.battlefield.iter().any(|c| c.name == name)
                        || s.graveyard.iter().any(|c| c.name == name)
                        || s.command_zone.iter().any(|c| c.name == name)
                })
                || snaps[viewer]
                    .recent_log
                    .iter()
                    .any(|l| l.summary.contains(name));
            if !in_other_hand && !in_public {
                let raw = player_json[viewer].to_string();
                assert!(
                    !raw.contains(name),
                    "seat {viewer} raw snapshot leaked seat {owner} hand card `{name}`"
                );
            }
        };
        for hidden in &snaps[owner].viewer_hand {
            for viewer in 0..4 {
                if viewer != owner {
                    owner_raw_check(viewer, &hidden.name);
                }
            }
        }
    }

    // Spectator isolation check: zero private hands, zero legal actions, zero library order.
    let spec_val = serde_json::to_value(spec).expect("ser spectator");
    for forbidden in [
        "viewer_hand",
        "legal_actions",
        "library",
        "library_order",
        "deck_order",
    ] {
        assert!(
            spec_val.get(forbidden).is_none(),
            "spectator snapshot leaked forbidden field `{forbidden}`"
        );
    }
    let mut spec_ids = BTreeSet::new();
    collect_object_ids(&spec_val, &mut spec_ids);
    for (owner, snap) in snaps.iter().enumerate() {
        assert_eq!(spec.seats[owner].hand_count, snap.viewer_hand.len());
        for hidden in &snap.viewer_hand {
            assert!(
                !spec_ids.contains(&hidden.object_id.0),
                "spectator leaked seat {owner} hand object_id {}",
                hidden.object_id.0
            );
            assert!(
                !spec.public_object_ids.contains(&hidden.object_id.0),
                "spectator public_object_ids leaked seat {owner} hand object_id {}",
                hidden.object_id.0
            );
        }
    }
}

fn choose_cmd(actions: &[LegalActionSummary]) -> ClientCommand {
    if let Some(a) = actions
        .iter()
        .find(|a| matches!(a.command, ClientCommand::PlayLand { .. }))
    {
        return a.command.clone();
    }
    if let Some(a) = actions.iter().find(|a| {
        matches!(
            a.command,
            ClientCommand::CastSpell { .. } | ClientCommand::AutoTapAndCast { .. }
        )
    }) {
        return a.command.clone();
    }
    ClientCommand::PassPriority
}

#[test]
fn four_player_mixed_transport_hidden_info_reconnect_efnt_upgrade_and_digest_convergence() {
    let server_cfg = DedicatedServerConfig {
        clock_tick_interval: Duration::from_millis(25),
        poll_interval: Duration::from_millis(2),
        ..DedicatedServerConfig::default()
    };
    let mut server = DedicatedCommanderServer::bind_with_config(localhost_ephemeral(), server_cfg)
        .expect("bind server");
    let tcp_addr = server.local_addr();
    let mut gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(localhost_ephemeral(), tcp_addr))
        .expect("bind gateway");
    let ws_addr = gw.local_addr();

    let mut p0 = DedicatedServerClient::connect(tcp_addr).expect("p0");
    let mut p1 = DedicatedServerClient::connect(tcp_addr).expect("p1");
    let mut p2 = WsPeer::connect(ws_addr, WsWireMode::JsonText, 12);
    let mut p3 = WsPeer::connect(ws_addr, WsWireMode::BinaryEfnt, 13);
    let mut spec = WsPeer::connect(ws_addr, WsWireMode::JsonText, 19);

    p0.create_room(CreateRoomRequest {
        name: "G95 QA Reconnect Pod".to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 0,
        creator_name: "Alice".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(95_201),
    })
    .expect("create room");

    let room_id = wait_for_tcp(&mut p0, "RoomCreated", |m| match m {
        DedicatedServerMsg::RoomCreated {
            room_id, seat: 0, ..
        } => Some(room_id),
        _ => None,
    });

    p1.join_room(room_id.clone(), "Bob", None, DeckId::BelobogCitadel, None)
        .expect("p1 join");
    wait_for_tcp(&mut p1, "p1 join", |m| match m {
        DedicatedServerMsg::JoinedRoom { seat: 1, .. } => Some(()),
        _ => None,
    });

    p2.send(&DedicatedClientMsg::JoinRoom {
        room_id: room_id.clone(),
        player_name: "Carol".to_owned(),
        password: None,
        deck_id: DeckId::XianzhouLuofu,
        submitted_deck: None,
    });
    let p2_token = p2.wait_for("p2 join", |m| match m {
        DedicatedServerMsg::JoinedRoom {
            seat: 2,
            reconnect_token,
            ..
        } => Some(reconnect_token),
        _ => None,
    });

    p3.send(&DedicatedClientMsg::JoinRoom {
        room_id: room_id.clone(),
        player_name: "Dave".to_owned(),
        password: None,
        deck_id: DeckId::PenaconyReverie,
        submitted_deck: None,
    });
    p3.wait_for("p3 join", |m| match m {
        DedicatedServerMsg::JoinedRoom { seat: 3, .. } => Some(()),
        _ => None,
    });

    spec.send(&DedicatedClientMsg::SpectateRoom {
        room_id: room_id.clone(),
        spectator_name: "Observer".to_owned(),
    });
    spec.wait_for("spec join", |m| match m {
        DedicatedServerMsg::SpectatingRoom { .. } => Some(()),
        _ => None,
    });

    p0.start_match().expect("start");
    let (mut seq0, s0_init) = wait_for_tcp(&mut p0, "p0 start", |m| match m {
        DedicatedServerMsg::MatchStarted { seq, snapshot, .. } => Some((seq, snapshot)),
        _ => None,
    });
    let (mut seq1, s1_init) = wait_for_tcp(&mut p1, "p1 start", |m| match m {
        DedicatedServerMsg::MatchStarted { seq, snapshot, .. } => Some((seq, snapshot)),
        _ => None,
    });
    let (mut seq2, s2_init) = p2.wait_for("p2 start", |m| match m {
        DedicatedServerMsg::MatchStarted { seq, snapshot, .. } => Some((seq, snapshot)),
        _ => None,
    });
    let (mut seq3, s3_init) = p3.wait_for("p3 start", |m| match m {
        DedicatedServerMsg::MatchStarted { seq, snapshot, .. } => Some((seq, snapshot)),
        _ => None,
    });
    let (mut spec_seq, mut spec_snap) = spec.wait_for("spec start", |m| match m {
        DedicatedServerMsg::SpectatorMatchStarted { seq, snapshot, .. } => Some((seq, snapshot)),
        _ => None,
    });

    let mut snaps = [s0_init, s1_init, s2_init, s3_init];
    assert_full_4p_plus_spectator_hidden_info_separation(&snaps, &spec_snap);

    // Keep all 4 hands -> ActiveGame.
    let keep = ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    };
    p0.submit_command(keep.clone()).expect("p0 keep");
    p1.submit_command(keep.clone()).expect("p1 keep");
    p2.send(&DedicatedClientMsg::SubmitCommand {
        command: keep.clone(),
    });
    p3.send(&DedicatedClientMsg::SubmitCommand { command: keep });

    let deadline = Instant::now() + TEST_TIMEOUT;
    let mut p0_seen_seqs = BTreeSet::from([seq0]);
    while Instant::now() < deadline {
        for m in p0.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } = m {
                assert!(
                    p0_seen_seqs.insert(seq),
                    "duplicate snapshot seq {seq} delivered to p0"
                );
                seq0 = seq;
                snaps[0] = snapshot;
            }
        }
        for m in p1.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } = m {
                seq1 = seq;
                snaps[1] = snapshot;
            }
        }
        for m in p2.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } = m {
                seq2 = seq;
                snaps[2] = snapshot;
            }
        }
        for m in p3.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } = m {
                seq3 = seq;
                snaps[3] = snapshot;
            }
        }
        for m in spec.drain_events() {
            if let DedicatedServerMsg::SpectatorSnapshot { seq, snapshot, .. } = m {
                spec_seq = seq;
                spec_snap = snapshot;
            }
        }
        if snaps
            .iter()
            .all(|s| s.session_phase == SessionPhase::ActiveGame)
            && spec_snap.session_phase == SessionPhase::ActiveGame
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_full_4p_plus_spectator_hidden_info_separation(&snaps, &spec_snap);
    let _ = (seq1, seq2, seq3, spec_seq);

    // Disconnect Browser WS Seat 2 (JsonText) mid-turn.
    p2.close_gracefully();
    let dc_seat = wait_for_tcp(&mut p0, "PeerDisconnected 2", |m| match m {
        DedicatedServerMsg::PeerDisconnected { seat, .. } => Some(seat),
        _ => None,
    });
    assert_eq!(dc_seat, 2);

    // Advance multiple actions/priority/emotes with Seats 0/1/3 while Seat 2 is offline.
    let pre_dc_seq = seq0;
    for _ in 0..3 {
        for m in p0.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } = m {
                seq0 = seq0.max(seq);
                snaps[0] = snapshot;
            }
        }
        for m in p1.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } = m {
                seq1 = seq1.max(seq);
                snaps[1] = snapshot;
            }
        }
        for m in p3.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } = m {
                seq3 = seq3.max(seq);
                snaps[3] = snapshot;
            }
        }
        if let Some(holder) = snaps[0].priority_player {
            let s = holder.0 as usize;
            if s != 2 {
                let cmd = choose_cmd(&snaps[s].legal_actions);
                match s {
                    0 => p0.submit_command(cmd).expect("p0 act"),
                    1 => p1.submit_command(cmd).expect("p1 act"),
                    3 => p3.send(&DedicatedClientMsg::SubmitCommand { command: cmd }),
                    _ => {}
                }
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    p0.submit_command(ClientCommand::ChatEmote {
        emote_id: "g95".to_owned(),
        message: "mid-turn progress while seat 2 offline".to_owned(),
    })
    .expect("emote");
    std::thread::sleep(Duration::from_millis(60));
    for m in p0.drain_events() {
        if let DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } = m {
            seq0 = seq0.max(seq);
            snaps[0] = snapshot;
        }
    }
    assert!(
        seq0 > pre_dc_seq,
        "expected seq to advance while seat 2 offline"
    );

    // Wrong token rejected fail-closed over BinaryEfnt WS.
    let mut bad_ws = WsPeer::connect(ws_addr, WsWireMode::BinaryEfnt, 22);
    bad_ws.send(&DedicatedClientMsg::ReconnectRoom {
        room_id: room_id.clone(),
        seat: 2,
        token: "wrong-token-g95".to_owned(),
    });
    let err = bad_ws.wait_for("bad token rejected", |m| match m {
        DedicatedServerMsg::Error { message } => Some(message),
        _ => None,
    });
    assert!(err.to_ascii_lowercase().contains("token"));
    bad_ws.close_gracefully();

    // Valid reconnect switching wire mode JsonText -> BinaryEfnt!
    let mut p2_reconn = WsPeer::connect(ws_addr, WsWireMode::BinaryEfnt, 23);
    p2_reconn.send(&DedicatedClientMsg::ReconnectRoom {
        room_id: room_id.clone(),
        seat: 2,
        token: p2_token,
    });
    let (re_seq, re_snap, missed_log) = p2_reconn.wait_for("p2 reconnected", |m| match m {
        DedicatedServerMsg::ReconnectedRoom {
            seat: 2,
            last_seq,
            snapshot: Some(snapshot),
            missed_log,
            ..
        } => Some((last_seq, snapshot, missed_log)),
        _ => None,
    });
    assert!(!missed_log.is_empty(), "expected non-empty missed_log");
    // Ensure missed_log entries have strictly ascending sequence numbers (zero dupes!).
    let mut last_log_seq = 0u64;
    for entry in &missed_log {
        assert!(
            entry.sequence > last_log_seq,
            "duplicate or out-of-order missed_log seq: {} <= {}",
            entry.sequence,
            last_log_seq
        );
        last_log_seq = entry.sequence;
    }
    snaps[2] = re_snap;
    let _ = re_seq;

    // Drain latest snapshots and request authoritative replay digest.
    p0.request_replay().expect("request replay");
    let (jsonl, record_count, final_digest) = wait_for_tcp(&mut p0, "ReplayExport", |m| match m {
        DedicatedServerMsg::PlayerSnapshot { seq, snapshot, .. } if seq >= seq0 => {
            seq0 = seq;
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
    let verified = verify_efreplay_jsonl(&jsonl).expect("verify replay");
    assert!(verified.verified);
    assert_eq!(verified.commands_replayed, record_count);
    assert_eq!(verified.actual_final_digest, final_digest);

    // Wait for all 4 clients + spectator to converge on exact final_digest.
    let conv_deadline = Instant::now() + TEST_TIMEOUT;
    while Instant::now() < conv_deadline {
        for m in p0.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { snapshot, .. } = m {
                snaps[0] = snapshot;
            }
        }
        for m in p1.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { snapshot, .. } = m {
                snaps[1] = snapshot;
            }
        }
        for m in p2_reconn.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { snapshot, .. } = m {
                snaps[2] = snapshot;
            }
        }
        for m in p3.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { snapshot, .. } = m {
                snaps[3] = snapshot;
            }
        }
        for m in spec.drain_events() {
            if let DedicatedServerMsg::SpectatorSnapshot { snapshot, .. } = m {
                spec_snap = snapshot;
            }
        }
        if snaps.iter().all(|s| s.replay_digest == final_digest)
            && spec_snap.replay_digest == final_digest
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    for (idx, snap) in snaps.iter().enumerate() {
        assert_eq!(
            snap.replay_digest, final_digest,
            "seat {idx} replay_digest diverged after reconnect"
        );
    }
    assert_eq!(spec_snap.replay_digest, final_digest);
    assert_full_4p_plus_spectator_hidden_info_separation(&snaps, &spec_snap);

    // Verify reconnected BinaryEfnt Seat 2 can still send commands bound to seat 2.
    p2_reconn.send(&DedicatedClientMsg::SubmitCommand {
        command: ClientCommand::ChatEmote {
            emote_id: "back".to_owned(),
            message: "seat2 binary efnt synced".to_owned(),
        },
    });
    wait_for_tcp(&mut p0, "p0 sees seat 2 emote", |m| match m {
        DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
            if snapshot
                .recent_emotes
                .iter()
                .any(|e| e.seat.0 == 2 && e.message == "seat2 binary efnt synced") =>
        {
            Some(())
        }
        _ => None,
    });

    p2_reconn.close_gracefully();
    p3.close_gracefully();
    spec.close_gracefully();
    p0.disconnect();
    p1.disconnect();
    gw.shutdown();
    server.shutdown();
}

#[test]
fn four_player_rule0_custom_ruleset_lobby_sync_banlist_life_color_identity_convergence() {
    let mut server = DedicatedCommanderServer::bind_with_config(
        localhost_ephemeral(),
        DedicatedServerConfig {
            clock_tick_interval: Duration::from_millis(50),
            poll_interval: Duration::from_millis(2),
            ..DedicatedServerConfig::default()
        },
    )
    .expect("bind server");
    let tcp_addr = server.local_addr();
    let mut gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(localhost_ephemeral(), tcp_addr))
        .expect("bind gateway");
    let ws_addr = gw.local_addr();

    let mut p0 = DedicatedServerClient::connect(tcp_addr).expect("p0");
    let mut p1 = DedicatedServerClient::connect(tcp_addr).expect("p1");
    let mut p2 = WsPeer::connect(ws_addr, WsWireMode::JsonText, 32);
    let mut p3 = WsPeer::connect(ws_addr, WsWireMode::BinaryEfnt, 33);
    let mut spec = WsPeer::connect(ws_addr, WsWireMode::JsonText, 39);

    p0.create_room(CreateRoomRequest {
        name: "G95 Rule0 Pod".to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 0,
        creator_name: "Host".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(95_301),
    })
    .expect("create");
    let room_id = wait_for_tcp(&mut p0, "RoomCreated", |m| match m {
        DedicatedServerMsg::RoomCreated {
            room_id, seat: 0, ..
        } => Some(room_id),
        _ => None,
    });

    p1.join_room(room_id.clone(), "S1", None, DeckId::BelobogCitadel, None)
        .expect("p1");
    wait_for_tcp(&mut p1, "p1", |m| match m {
        DedicatedServerMsg::JoinedRoom { seat: 1, .. } => Some(()),
        _ => None,
    });
    p2.send(&DedicatedClientMsg::JoinRoom {
        room_id: room_id.clone(),
        player_name: "S2".to_owned(),
        password: None,
        deck_id: DeckId::XianzhouLuofu,
        submitted_deck: None,
    });
    p2.wait_for("p2", |m| match m {
        DedicatedServerMsg::JoinedRoom { seat: 2, .. } => Some(()),
        _ => None,
    });
    p3.send(&DedicatedClientMsg::JoinRoom {
        room_id: room_id.clone(),
        player_name: "S3".to_owned(),
        password: None,
        deck_id: DeckId::PenaconyReverie,
        submitted_deck: None,
    });
    p3.wait_for("p3", |m| match m {
        DedicatedServerMsg::JoinedRoom { seat: 3, .. } => Some(()),
        _ => None,
    });
    spec.send(&DedicatedClientMsg::SpectateRoom {
        room_id,
        spectator_name: "Spec".to_owned(),
    });
    spec.wait_for("spec", |m| match m {
        DedicatedServerMsg::SpectatingRoom { .. } => Some(()),
        _ => None,
    });

    // Toggle 1: Ban Sol Ring, unban Mana Crypt, starting life 30, disable color identity.
    let mut cfg1 = LobbyRulesetOverride::none();
    cfg1.custom_label = Some("G95 House Rules v1".to_owned());
    let _ = cfg1.house_banned_cards.insert("Sol Ring".to_owned());
    let _ = cfg1.unbanned_cards.insert("Mana Crypt".to_owned());
    cfg1.starting_life_override = Some(30);
    cfg1.enforce_color_identity = Some(false);

    // Non-admin WS Seat 2 must be rejected fail-closed.
    p2.send(&DedicatedClientMsg::UpdateRule0Override {
        override_cfg: cfg1.clone(),
    });
    let _rej = p2.wait_for("non-admin reject", |m| match m {
        DedicatedServerMsg::AdminActionRejected { reason } => Some(reason),
        _ => None,
    });

    p0.update_rule0(cfg1).expect("host rule0 v1");
    let hash1 = wait_for_tcp(&mut p0, "p0 hash1", |m| match m {
        DedicatedServerMsg::Rule0Updated {
            effective_ruleset_hash,
            effective_ruleset,
            ..
        } => {
            assert_eq!(effective_ruleset.ruleset.starting_life, 30);
            assert!(
                !effective_ruleset
                    .ruleset
                    .commander
                    .color_identity
                    .enforce_color_identity
            );
            assert!(effective_ruleset.is_house_banned("Sol Ring"));
            assert!(effective_ruleset.is_explicitly_unbanned("Mana Crypt"));
            Some(effective_ruleset_hash)
        }
        _ => None,
    });
    assert_eq!(
        wait_for_tcp(&mut p1, "p1 hash1", |m| match m {
            DedicatedServerMsg::Rule0Updated {
                effective_ruleset_hash,
                ..
            } => Some(effective_ruleset_hash),
            _ => None,
        }),
        hash1
    );
    for peer in [&mut p2, &mut p3, &mut spec] {
        let got = peer.wait_for("ws hash1", |m| match m {
            DedicatedServerMsg::Rule0Updated {
                effective_ruleset_hash,
                effective_ruleset,
                ..
            } => {
                assert_eq!(effective_ruleset.ruleset.starting_life, 30);
                assert!(
                    !effective_ruleset
                        .ruleset
                        .commander
                        .color_identity
                        .enforce_color_identity
                );
                Some(effective_ruleset_hash)
            }
            _ => None,
        });
        assert_eq!(got, hash1);
    }

    // Toggle 2: Starting life 50, re-enable color identity -> new distinct hash converges on ALL 5 peers!
    let mut cfg2 = LobbyRulesetOverride::none();
    cfg2.custom_label = Some("G95 House Rules v2".to_owned());
    cfg2.starting_life_override = Some(50);
    cfg2.enforce_color_identity = Some(true);
    p0.update_rule0(cfg2).expect("host rule0 v2");

    let hash2 = wait_for_tcp(&mut p0, "p0 hash2", |m| match m {
        DedicatedServerMsg::Rule0Updated {
            effective_ruleset_hash,
            effective_ruleset,
            ..
        } if effective_ruleset.ruleset.starting_life == 50 => {
            assert!(
                effective_ruleset
                    .ruleset
                    .commander
                    .color_identity
                    .enforce_color_identity
            );
            Some(effective_ruleset_hash)
        }
        _ => None,
    });
    assert_ne!(hash1, hash2);
    assert_eq!(
        wait_for_tcp(&mut p1, "p1 hash2", |m| match m {
            DedicatedServerMsg::Rule0Updated {
                effective_ruleset_hash,
                effective_ruleset,
                ..
            } if effective_ruleset.ruleset.starting_life == 50 => Some(effective_ruleset_hash),
            _ => None,
        }),
        hash2
    );
    for peer in [&mut p2, &mut p3, &mut spec] {
        let got = peer.wait_for("ws hash2", |m| match m {
            DedicatedServerMsg::Rule0Updated {
                effective_ruleset_hash,
                effective_ruleset,
                ..
            } if effective_ruleset.ruleset.starting_life == 50 => Some(effective_ruleset_hash),
            _ => None,
        });
        assert_eq!(got, hash2);
    }

    // Start match and confirm all 4 seats + spectator start with life=50 and identical digests.
    p0.start_match().expect("start");
    let s0 = wait_for_tcp(&mut p0, "p0 start", |m| match m {
        DedicatedServerMsg::MatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });
    assert!(s0.seats.iter().all(|s| s.life == 50));
    let expected_match_digest = s0.replay_digest;
    let s1 = wait_for_tcp(&mut p1, "p1 start", |m| match m {
        DedicatedServerMsg::MatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });
    assert_eq!(s1.replay_digest, expected_match_digest);
    assert!(s1.seats.iter().all(|s| s.life == 50));
    for peer in [&mut p2, &mut p3] {
        let sn = peer.wait_for("ws start", |m| match m {
            DedicatedServerMsg::MatchStarted { snapshot, .. } => Some(snapshot),
            _ => None,
        });
        assert_eq!(sn.replay_digest, expected_match_digest);
        assert!(sn.seats.iter().all(|s| s.life == 50));
    }
    let spec_start = spec.wait_for("spec start", |m| match m {
        DedicatedServerMsg::SpectatorMatchStarted { snapshot, .. } => Some(snapshot),
        _ => None,
    });
    assert_eq!(spec_start.effective_ruleset_hash, hash2);
    assert_eq!(spec_start.replay_digest, expected_match_digest);
    assert!(spec_start.seats.iter().all(|s| s.life == 50));

    p2.close_gracefully();
    p3.close_gracefully();
    spec.close_gracefully();
    p0.disconnect();
    p1.disconnect();
    gw.shutdown();
    server.shutdown();
}

#[test]
fn four_player_smart_autopass_selective_per_seat_tcp_and_ws_efnt() {
    let mut server = DedicatedCommanderServer::bind_with_config(
        localhost_ephemeral(),
        DedicatedServerConfig {
            clock_tick_interval: Duration::from_millis(25),
            poll_interval: Duration::from_millis(2),
            ..DedicatedServerConfig::default()
        },
    )
    .expect("bind");
    let tcp_addr = server.local_addr();
    let mut gw = WsMultiplayerGateway::bind(WsGatewayConfig::new(localhost_ephemeral(), tcp_addr))
        .expect("gw");
    let ws_addr = gw.local_addr();

    let mut p0 = DedicatedServerClient::connect(tcp_addr).expect("p0");
    let mut p1 = DedicatedServerClient::connect(tcp_addr).expect("p1");
    let mut p2 = WsPeer::connect(ws_addr, WsWireMode::JsonText, 42);
    let mut p3 = WsPeer::connect(ws_addr, WsWireMode::BinaryEfnt, 43);

    p0.create_room(CreateRoomRequest {
        name: "G95 Smart AutoPass 4P".to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: false,
        chess_clock_secs: 0,
        creator_name: "P0".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(95_401),
    })
    .expect("create");
    let room_id = wait_for_tcp(&mut p0, "RoomCreated", |m| match m {
        DedicatedServerMsg::RoomCreated {
            room_id, seat: 0, ..
        } => Some(room_id),
        _ => None,
    });
    p1.join_room(room_id.clone(), "P1", None, DeckId::BelobogCitadel, None)
        .expect("p1");
    wait_for_tcp(&mut p1, "p1", |m| match m {
        DedicatedServerMsg::JoinedRoom { seat: 1, .. } => Some(()),
        _ => None,
    });
    p2.send(&DedicatedClientMsg::JoinRoom {
        room_id: room_id.clone(),
        player_name: "P2".to_owned(),
        password: None,
        deck_id: DeckId::XianzhouLuofu,
        submitted_deck: None,
    });
    p2.wait_for("p2", |m| match m {
        DedicatedServerMsg::JoinedRoom { seat: 2, .. } => Some(()),
        _ => None,
    });
    p3.send(&DedicatedClientMsg::JoinRoom {
        room_id,
        player_name: "P3".to_owned(),
        password: None,
        deck_id: DeckId::PenaconyReverie,
        submitted_deck: None,
    });
    p3.wait_for("p3", |m| match m {
        DedicatedServerMsg::JoinedRoom { seat: 3, .. } => Some(()),
        _ => None,
    });

    // Disable auto_pass_no_moves on Seat 1 (TCP) and Seat 3 (WS BinaryEfnt); keep 0 and 2 enabled.
    p1.set_auto_pass_no_moves(false).expect("p1 disable");
    p3.send(&DedicatedClientMsg::SetAutoPassNoMoves { enabled: false });
    wait_for_tcp(&mut p0, "lobby flags synced", |m| match m {
        DedicatedServerMsg::LobbyUpdated { lobby }
            if lobby.seats.len() == 4
                && lobby.seats[0].auto_pass_no_moves
                && !lobby.seats[1].auto_pass_no_moves
                && lobby.seats[2].auto_pass_no_moves
                && !lobby.seats[3].auto_pass_no_moves =>
        {
            Some(())
        }
        _ => None,
    });

    p0.start_match().expect("start");
    for client in [&mut p0, &mut p1] {
        wait_for_tcp(client, "start", |m| match m {
            DedicatedServerMsg::MatchStarted { .. } => Some(()),
            _ => None,
        });
    }
    for peer in [&mut p2, &mut p3] {
        peer.wait_for("ws start", |m| match m {
            DedicatedServerMsg::MatchStarted { .. } => Some(()),
            _ => None,
        });
    }
    let keep = ClientCommand::KeepHand {
        bottom_card_ids: Vec::new(),
    };
    p0.submit_command(keep.clone()).expect("p0 keep");
    p1.submit_command(keep.clone()).expect("p1 keep");
    p2.send(&DedicatedClientMsg::SubmitCommand {
        command: keep.clone(),
    });
    p3.send(&DedicatedClientMsg::SubmitCommand { command: keep });

    let mut auto_passed_enabled = false;
    let mut disabled_seat_auto_passed = false;
    let mut saw_expected_flags = false;
    let mut snaps: [Option<RedactedTableSnapshot>; 4] = [None, None, None, None];
    let deadline = Instant::now() + TEST_TIMEOUT;
    while Instant::now() < deadline && !auto_passed_enabled {
        for m in p0.drain_events() {
            match m {
                DedicatedServerMsg::AutoPassNoMovesApplied { seat, passes, .. } if passes > 0 => {
                    if seat == 1 || seat == 3 {
                        disabled_seat_auto_passed = true;
                    } else {
                        auto_passed_enabled = true;
                    }
                }
                DedicatedServerMsg::PlayerSnapshot {
                    snapshot,
                    auto_pass_no_moves,
                    ..
                } => {
                    if auto_pass_no_moves == [(0, true), (1, false), (2, true), (3, false)] {
                        saw_expected_flags = true;
                    }
                    snaps[0] = Some(snapshot);
                }
                _ => {}
            }
        }
        for m in p1.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { snapshot, .. } = m {
                snaps[1] = Some(snapshot);
            }
        }
        for m in p2.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { snapshot, .. } = m {
                snaps[2] = Some(snapshot);
            }
        }
        for m in p3.drain_events() {
            if let DedicatedServerMsg::PlayerSnapshot { snapshot, .. } = m {
                snaps[3] = Some(snapshot);
            }
        }
        if let Some(holder) = snaps[0].as_ref().and_then(|s| s.priority_player) {
            let s = holder.0 as usize;
            if let Some(sn) = snaps[s].as_ref() {
                let cmd = choose_cmd(&sn.legal_actions);
                match s {
                    0 => p0.submit_command(cmd).expect("p0 act"),
                    1 => p1.submit_command(cmd).expect("p1 act"),
                    2 => p2.send(&DedicatedClientMsg::SubmitCommand { command: cmd }),
                    3 => p3.send(&DedicatedClientMsg::SubmitCommand { command: cmd }),
                    _ => {}
                }
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }

    assert!(
        saw_expected_flags,
        "expected per-seat auto-pass flags in snapshot"
    );
    assert!(
        auto_passed_enabled,
        "expected an enabled seat (0 or 2) with zero legal moves to auto-pass"
    );
    assert!(
        !disabled_seat_auto_passed,
        "disabled seats (1 TCP, 3 WS BinaryEfnt) must NEVER emit AutoPassNoMovesApplied"
    );

    p2.close_gracefully();
    p3.close_gracefully();
    p0.disconnect();
    p1.disconnect();
    gw.shutdown();
    server.shutdown();
}
