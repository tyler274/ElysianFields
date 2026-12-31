//! Integration tests for `ef-commander-tcp-net` over real loopback `127.0.0.1:0` TCP sockets.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::{Duration, Instant};

use ef_commander_tcp_net::{
    CHANNEL_CONTROL, ClientNetEvent, CommanderTcpNetShowcaseReport, FRAME_MAGIC, FrameHeader,
    HEADER_LEN, LiveTcpClient, LiveTcpPodServer, LobbySeat, LobbySnapshot, MAX_PAYLOAD_BYTES,
    PROTOCOL_VERSION, PodCommandHandler, SERVER_SEAT_ID, ServerConfig, ServerLimits, TcpNetError,
    WireMessage, compute_frame_checksum, decode_raw_frame, decode_wire_frame, encode_raw_frame,
    encode_wire_frame, run_commander_tcp_net_showcase, run_commander_tcp_net_showcase_json,
    try_pop_frame,
};

const TIMEOUT: Duration = Duration::from_secs(3);

fn localhost_ephemeral() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

fn wait_for(
    client: &mut LiveTcpClient,
    timeout: Duration,
    mut pred: impl FnMut(&ClientNetEvent) -> bool,
) -> ClientNetEvent {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(ev) = client.poll_event() {
            if pred(&ev) {
                return ev;
            }
        } else {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    panic!("timed out waiting for expected ClientNetEvent");
}

fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if cond() {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("timed out waiting for condition");
}

fn join_client(addr: SocketAddr, name: &str, deck_id: &str) -> (LiveTcpClient, u8, String) {
    let mut client = LiveTcpClient::connect_with_timeout(addr, TIMEOUT).expect("connect failed");
    client.send_join(name, deck_id).expect("send_join failed");
    let ev = wait_for(&mut client, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Connected { .. })
    });
    match ev {
        ClientNetEvent::Connected {
            seat,
            reconnect_token,
            ..
        } => (client, seat, reconnect_token),
        other => panic!("expected Connected, got {other:?}"),
    }
}

struct TestPodHandler {
    seats: Vec<LobbySeat>,
    match_started: bool,
    command_count: usize,
    bot_ticks_remaining: usize,
    bot_steps_done: Arc<AtomicUsize>,
    history: Vec<String>,
}

impl TestPodHandler {
    fn new(bot_ticks_remaining: usize, bot_steps_done: Arc<AtomicUsize>) -> Self {
        Self {
            seats: Vec::new(),
            match_started: false,
            command_count: 0,
            bot_ticks_remaining,
            bot_steps_done,
            history: Vec::new(),
        }
    }
}

impl Default for TestPodHandler {
    fn default() -> Self {
        Self::new(0, Arc::new(AtomicUsize::new(0)))
    }
}

impl PodCommandHandler for TestPodHandler {
    fn on_join(&mut self, seat: u8, name: String, deck_id: String) -> Result<(), String> {
        if self.seats.iter().any(|s| s.seat == seat) {
            return Err(format!("duplicate seat {seat}"));
        }
        self.seats.push(LobbySeat {
            seat,
            name,
            deck_id,
            connected: true,
            ready: false,
            is_bot: false,
        });
        Ok(())
    }

    fn on_start_match(&mut self, requester_seat: u8) -> Result<(), String> {
        if requester_seat != 0 {
            return Err("only seat 0 may start the match".to_string());
        }
        if self.seats.is_empty() {
            return Err("cannot start empty pod".to_string());
        }
        self.match_started = true;
        Ok(())
    }

    fn on_command(&mut self, seat: u8, payload_json: &str) -> Result<(), String> {
        if !self.match_started {
            return Err("match has not started yet".to_string());
        }
        if payload_json.contains("illegal") {
            return Err(format!("illegal play rejected for seat {seat}"));
        }
        self.command_count += 1;
        self.history.push(format!("s{seat}:{payload_json}"));
        Ok(())
    }

    fn snapshot_json_for_seat(&self, seat: u8) -> String {
        serde_json::json!({
            "seat": seat,
            "private_hand": format!("SECRET_CARD_FOR_SEAT_{seat}"),
            "command_count": self.command_count,
            "bot_steps": self.bot_steps_done.load(Ordering::Relaxed),
            "history": self.history,
        })
        .to_string()
    }

    fn lobby_snapshot(&self) -> LobbySnapshot {
        LobbySnapshot {
            pod_id: "test-pod".to_string(),
            max_seats: 4,
            host_seat: self.seats.first().map(|s| s.seat),
            match_started: self.match_started,
            seats: self.seats.clone(),
        }
    }

    fn step_bots(&mut self) -> bool {
        if self.match_started && self.bot_ticks_remaining > 0 {
            self.bot_ticks_remaining -= 1;
            self.bot_steps_done.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    fn is_match_started(&self) -> bool {
        self.match_started
    }
}

fn assert_isolated_for_seat(snapshot_json: &str, own_seat: u8) {
    let own_secret = format!("SECRET_CARD_FOR_SEAT_{own_seat}");
    assert!(
        snapshot_json.contains(&own_secret),
        "seat {own_seat} snapshot missing own secret: {snapshot_json}"
    );
    for other in 0u8..4 {
        if other != own_seat {
            let other_secret = format!("SECRET_CARD_FOR_SEAT_{other}");
            assert!(
                !snapshot_json.contains(&other_secret),
                "LEAK: seat {own_seat} received seat {other} secret in {snapshot_json}"
            );
        }
    }
}

#[test]
fn codec_header_roundtrip_and_checksum() {
    let msg = WireMessage::Join {
        name: "Stelle".to_string(),
        deck_id: "astral_express".to_string(),
    };
    let encoded = encode_wire_frame(SERVER_SEAT_ID, 7, 3, &msg, MAX_PAYLOAD_BYTES).unwrap();
    assert_eq!(&encoded[0..4], &FRAME_MAGIC);
    assert!(encoded.len() > HEADER_LEN);

    let decoded = decode_wire_frame(&encoded, MAX_PAYLOAD_BYTES).unwrap();
    assert_eq!(decoded.header.protocol_version, PROTOCOL_VERSION);
    assert_eq!(decoded.header.seat_id, SERVER_SEAT_ID);
    assert_eq!(decoded.header.channel_id, CHANNEL_CONTROL);
    assert_eq!(decoded.header.seq, 7);
    assert_eq!(decoded.header.ack, 3);
    assert_eq!(decoded.message, msg);

    let parsed_header = FrameHeader::from_bytes(&encoded[..HEADER_LEN], MAX_PAYLOAD_BYTES).unwrap();
    assert_eq!(parsed_header, decoded.header);
    let expected_crc = compute_frame_checksum(&parsed_header, &encoded[HEADER_LEN..]);
    assert_eq!(expected_crc, parsed_header.checksum);
}

#[test]
fn codec_rejects_bad_magic() {
    let msg = WireMessage::Ping { nonce: 1 };
    let mut encoded = encode_wire_frame(0, 1, 0, &msg, MAX_PAYLOAD_BYTES).unwrap();
    encoded[0..4].copy_from_slice(b"NOPE");
    let err = decode_wire_frame(&encoded, MAX_PAYLOAD_BYTES).unwrap_err();
    assert!(matches!(
        err,
        TcpNetError::BadMagic {
            got: [b'N', b'O', b'P', b'E']
        }
    ));
}

#[test]
fn codec_rejects_unsupported_version() {
    let msg = WireMessage::Ping { nonce: 2 };
    let mut encoded = encode_wire_frame(0, 1, 0, &msg, MAX_PAYLOAD_BYTES).unwrap();
    encoded[4..6].copy_from_slice(&99u16.to_le_bytes());
    let err = decode_wire_frame(&encoded, MAX_PAYLOAD_BYTES).unwrap_err();
    assert!(matches!(
        err,
        TcpNetError::UnsupportedVersion {
            expected: 1,
            got: 99
        }
    ));
}

#[test]
fn codec_rejects_invalid_seat_id() {
    let msg = WireMessage::Ping { nonce: 3 };
    let err = encode_wire_frame(4, 1, 0, &msg, MAX_PAYLOAD_BYTES).unwrap_err();
    assert!(matches!(err, TcpNetError::InvalidSeatId { got: 4 }));

    let mut encoded = encode_wire_frame(0, 1, 0, &msg, MAX_PAYLOAD_BYTES).unwrap();
    encoded[6] = 9;
    let err = decode_raw_frame(&encoded, MAX_PAYLOAD_BYTES).unwrap_err();
    assert!(matches!(err, TcpNetError::InvalidSeatId { got: 9 }));
}

#[test]
fn codec_rejects_oversized_payload_encode_and_decode() {
    let big = vec![b'a'; 128];
    let err = encode_raw_frame(0, CHANNEL_CONTROL, 1, 0, &big, 64).unwrap_err();
    assert!(matches!(
        err,
        TcpNetError::PayloadTooLarge {
            actual: 128,
            max: 64
        }
    ));

    let valid = encode_raw_frame(0, CHANNEL_CONTROL, 1, 0, &big, 256).unwrap();
    let err = decode_raw_frame(&valid, 64).unwrap_err();
    assert!(matches!(
        err,
        TcpNetError::PayloadTooLarge {
            actual: 128,
            max: 64
        }
    ));
}

#[test]
fn codec_rejects_checksum_mismatch_and_truncated_payload() {
    let msg = WireMessage::Ping { nonce: 42 };
    let mut encoded = encode_wire_frame(0, 1, 0, &msg, MAX_PAYLOAD_BYTES).unwrap();
    let last = encoded.len() - 1;
    encoded[last] ^= 0x01;
    let err = decode_wire_frame(&encoded, MAX_PAYLOAD_BYTES).unwrap_err();
    assert!(matches!(err, TcpNetError::ChecksumMismatch { .. }));

    let valid = encode_wire_frame(0, 1, 0, &msg, MAX_PAYLOAD_BYTES).unwrap();
    let err = decode_wire_frame(&valid[..valid.len() - 3], MAX_PAYLOAD_BYTES).unwrap_err();
    assert!(matches!(err, TcpNetError::TruncatedPayload { .. }));
}

#[test]
fn codec_try_pop_frame_handles_fragmented_and_coalesced_streams() {
    let f1 =
        encode_wire_frame(0, 1, 0, &WireMessage::Ping { nonce: 11 }, MAX_PAYLOAD_BYTES).unwrap();
    let f2 =
        encode_wire_frame(1, 2, 1, &WireMessage::Pong { nonce: 22 }, MAX_PAYLOAD_BYTES).unwrap();
    let mut wire = Vec::new();
    wire.extend_from_slice(&f1);
    wire.extend_from_slice(&f2);

    let mut stream_buf = Vec::new();
    let mut decoded = Vec::new();
    for byte in wire {
        stream_buf.push(byte);
        while let Some(frame) = try_pop_frame(&mut stream_buf, MAX_PAYLOAD_BYTES).unwrap() {
            decoded.push(frame.message);
        }
    }
    assert_eq!(
        decoded,
        vec![
            WireMessage::Ping { nonce: 11 },
            WireMessage::Pong { nonce: 22 },
        ]
    );
    assert!(stream_buf.is_empty());
}

#[test]
fn server_binds_ephemeral_port_and_shuts_down_cleanly() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    assert_ne!(server.local_addr().port(), 0);
    assert!(server.is_running());
    assert_eq!(server.connected_seat_count(), 0);

    server.shutdown();
    assert!(!server.is_running());
    // Idempotent second shutdown must not panic.
    server.shutdown();
}

#[test]
fn server_four_client_join_lobby_broadcast_and_unique_tokens() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    let mut clients = Vec::new();
    let mut tokens = HashSet::new();
    let mut seats = Vec::new();

    for idx in 0..4 {
        let (client, seat, token) =
            join_client(addr, &format!("Player{idx}"), &format!("deck_{idx}"));
        assert_eq!(seat, idx as u8);
        assert!(token.len() >= 16);
        assert!(tokens.insert(token));
        seats.push(seat);
        clients.push(client);
    }

    assert_eq!(seats, vec![0, 1, 2, 3]);
    assert_eq!(server.connected_seat_count(), 4);

    // Seat 0 must receive a LobbyUpdated containing all 4 seats.
    let lobby_ev = wait_for(
        &mut clients[0],
        TIMEOUT,
        |ev| matches!(ev, ClientNetEvent::LobbyUpdated(l) if l.seats.len() == 4),
    );
    if let ClientNetEvent::LobbyUpdated(lobby) = lobby_ev {
        assert_eq!(lobby.seats.len(), 4);
        assert!(lobby.seats.iter().all(|s| s.connected));
    }

    for client in &mut clients {
        client.disconnect();
    }
    server.shutdown();
}

#[test]
fn server_rejects_fifth_client_when_pod_full() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    let mut clients = Vec::new();
    for idx in 0..4 {
        let (c, _, _) = join_client(addr, &format!("P{idx}"), "deck");
        clients.push(c);
    }

    let mut fifth = LiveTcpClient::connect_with_timeout(addr, TIMEOUT).unwrap();
    fifth.send_join("Intruder", "deck").unwrap();
    let err_ev = wait_for(&mut fifth, TIMEOUT, |ev| {
        matches!(ev, ClientNetEvent::Error { .. })
    });
    match err_ev {
        ClientNetEvent::Error { message } => assert!(message.contains("full"), "{message}"),
        other => panic!("expected Error, got {other:?}"),
    }
    assert_eq!(server.connected_seat_count(), 4);

    fifth.disconnect();
    for client in &mut clients {
        client.disconnect();
    }
    server.shutdown();
}

#[test]
fn server_four_client_match_start_and_per_seat_snapshot_isolation() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    let mut clients = Vec::new();
    for idx in 0..4 {
        let (mut c, _, _) = join_client(addr, &format!("P{idx}"), &format!("deck_{idx}"));
        c.send_set_ready(true).unwrap();
        clients.push(c);
    }

    clients[0].send_start_match().unwrap();

    for (idx, client) in clients.iter_mut().enumerate() {
        let ev = wait_for(client, TIMEOUT, |e| {
            matches!(e, ClientNetEvent::MatchStarted { .. })
        });
        match ev {
            ClientNetEvent::MatchStarted { snapshot_json } => {
                assert_isolated_for_seat(&snapshot_json, idx as u8);
            }
            other => panic!("expected MatchStarted, got {other:?}"),
        }
    }

    for client in &mut clients {
        client.disconnect();
    }
    server.shutdown();
}

#[test]
fn server_command_fanout_and_strict_redaction_no_cross_seat_leak() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    let mut clients = Vec::new();
    for idx in 0..4 {
        let (c, _, _) = join_client(addr, &format!("Seat{idx}"), "deck");
        clients.push(c);
    }
    clients[0].send_start_match().unwrap();
    for client in &mut clients {
        wait_for(client, TIMEOUT, |e| {
            matches!(e, ClientNetEvent::MatchStarted { .. })
        });
    }

    clients[1]
        .send_command_json(r#"{"action":"cast_sol_ring"}"#)
        .unwrap();

    for (idx, client) in clients.iter_mut().enumerate() {
        let ev = wait_for(client, TIMEOUT, |e| {
            matches!(e, ClientNetEvent::Snapshot { .. })
        });
        match ev {
            ClientNetEvent::Snapshot { seq, snapshot_json } => {
                assert!(seq >= 1);
                assert_isolated_for_seat(&snapshot_json, idx as u8);
                assert!(snapshot_json.contains("cast_sol_ring"));
            }
            other => panic!("expected Snapshot, got {other:?}"),
        }
    }

    for client in &mut clients {
        client.disconnect();
    }
    server.shutdown();
}

#[test]
fn server_command_rejection_returns_only_to_requester() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    let (mut c0, _, _) = join_client(addr, "Host", "deck_a");
    let (mut c1, _, _) = join_client(addr, "Guest", "deck_b");

    // Non-host start request is rejected only to c1.
    c1.send_start_match().unwrap();
    let rej = wait_for(&mut c1, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    });
    assert!(matches!(rej, ClientNetEvent::CommandRejected { reason } if reason.contains("seat 0")));

    // Start properly from host, then send illegal command from seat 1.
    c0.send_start_match().unwrap();
    wait_for(&mut c0, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::MatchStarted { .. })
    });
    wait_for(&mut c1, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::MatchStarted { .. })
    });

    c1.send_command_json(r#"{"action":"illegal_move"}"#)
        .unwrap();
    let rej2 = wait_for(&mut c1, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    });
    assert!(
        matches!(rej2, ClientNetEvent::CommandRejected { reason } if reason.contains("illegal play"))
    );

    // Seat 0 must not receive seat 1's rejection.
    std::thread::sleep(Duration::from_millis(30));
    let c0_events = c0.drain_events();
    assert!(
        !c0_events
            .iter()
            .any(|e| matches!(e, ClientNetEvent::CommandRejected { .. })),
        "unexpected rejection leaked to seat 0: {c0_events:?}"
    );

    c0.disconnect();
    c1.disconnect();
    server.shutdown();
}

#[test]
fn server_rejects_bad_magic_frame_over_real_tcp_without_affecting_peers() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    let (mut good, _, _) = join_client(addr, "GoodPeer", "deck");

    let mut raw = TcpStream::connect_timeout(&addr, TIMEOUT).unwrap();
    raw.set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    raw.write_all(b"BAD!").unwrap();
    raw.flush().unwrap();

    let mut resp = vec![0u8; 512];
    let n = raw.read(&mut resp).unwrap_or(0);
    if n > 0 {
        let frame = decode_wire_frame(&resp[..n], MAX_PAYLOAD_BYTES).unwrap();
        assert!(matches!(frame.message, WireMessage::Error { .. }));
    }

    wait_until(TIMEOUT, || server.rejected_frame_count() >= 1);

    // Good client stays healthy and responsive.
    good.send_ping(99).unwrap();
    let pong = wait_for(&mut good, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Pong { nonce: 99 })
    });
    assert_eq!(pong, ClientNetEvent::Pong { nonce: 99 });

    good.disconnect();
    server.shutdown();
}

#[test]
fn server_rejects_bad_checksum_frame_over_real_tcp() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    let mut frame = encode_wire_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &WireMessage::Ping { nonce: 7 },
        MAX_PAYLOAD_BYTES,
    )
    .unwrap();
    let last = frame.len() - 1;
    frame[last] ^= 0xFF;

    let mut raw = TcpStream::connect_timeout(&addr, TIMEOUT).unwrap();
    raw.write_all(&frame).unwrap();
    raw.flush().unwrap();

    wait_until(TIMEOUT, || server.rejected_frame_count() == 1);
    server.shutdown();
}

#[test]
fn server_rejects_oversized_frame_header_over_real_tcp() {
    let cfg = ServerConfig {
        max_payload_bytes: 256,
        ..ServerConfig::default()
    };
    let mut server =
        LiveTcpPodServer::bind_with_config(localhost_ephemeral(), cfg, TestPodHandler::default())
            .expect("bind failed");
    let addr = server.local_addr();

    // Claim a 10 MiB payload in the header prefix alone.
    let mut bad_header = [0u8; HEADER_LEN];
    bad_header[0..4].copy_from_slice(&FRAME_MAGIC);
    bad_header[4..6].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    bad_header[6] = SERVER_SEAT_ID;
    bad_header[7] = CHANNEL_CONTROL;
    bad_header[24..28].copy_from_slice(&(10_000_000u32).to_le_bytes());

    let mut raw = TcpStream::connect_timeout(&addr, TIMEOUT).unwrap();
    raw.write_all(&bad_header).unwrap();
    raw.flush().unwrap();

    wait_until(TIMEOUT, || server.rejected_frame_count() == 1);
    server.shutdown();
}

#[test]
fn server_rejects_seat_header_spoofing_fail_closed() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    // Perform real Join as seat 0 over raw TCP, then send a frame stamped as seat 1.
    let mut raw = TcpStream::connect_timeout(&addr, TIMEOUT).unwrap();
    raw.set_read_timeout(Some(TIMEOUT)).unwrap();
    let join = encode_wire_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &WireMessage::Join {
            name: "Spoofer".to_string(),
            deck_id: "deck".to_string(),
        },
        MAX_PAYLOAD_BYTES,
    )
    .unwrap();
    raw.write_all(&join).unwrap();
    let mut read_buf = vec![0u8; 1024];
    let n = raw.read(&mut read_buf).unwrap();
    let welcome = decode_wire_frame(&read_buf[..n], MAX_PAYLOAD_BYTES).unwrap();
    assert!(matches!(
        welcome.message,
        WireMessage::Welcome { seat: 0, .. }
    ));

    let spoofed = encode_wire_frame(
        1, // spoofed seat id!
        2,
        1,
        &WireMessage::SetReady { ready: true },
        MAX_PAYLOAD_BYTES,
    )
    .unwrap();
    raw.write_all(&spoofed).unwrap();

    wait_until(TIMEOUT, || server.rejected_frame_count() == 1);
    wait_until(TIMEOUT, || server.connected_seat_count() == 0);
    server.shutdown();
}

#[test]
fn server_rejects_wrong_reconnect_token_and_unknown_seat() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    let (mut c0, seat0, _real_token) = join_client(addr, "Alice", "deck");
    c0.disconnect();
    wait_until(TIMEOUT, || server.connected_seat_count() == 0);

    // Wrong token for existing seat.
    let mut bad = LiveTcpClient::connect_with_timeout(addr, TIMEOUT).unwrap();
    bad.send_reconnect(seat0, "deadbeefdeadbeefdeadbeefdeadbeef")
        .unwrap();
    let ev = wait_for(&mut bad, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Error { .. })
    });
    assert!(matches!(ev, ClientNetEvent::Error { message } if message.contains("token")));
    assert_eq!(server.connected_seat_count(), 0);
    bad.disconnect();

    // Unoccupied seat.
    let mut bad2 = LiveTcpClient::connect_with_timeout(addr, TIMEOUT).unwrap();
    bad2.send_reconnect(2, "00000000000000000000000000000000")
        .unwrap();
    let ev2 = wait_for(&mut bad2, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Error { .. })
    });
    assert!(matches!(ev2, ClientNetEvent::Error { message } if message.contains("token")));
    bad2.disconnect();

    assert!(server.rejected_frame_count() >= 2);
    server.shutdown();
}

#[test]
fn server_valid_token_reconnect_delivers_catchup_snapshot_and_peer_notice() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    let (mut c0, _, _) = join_client(addr, "Host", "deck_a");
    let (mut c1, seat1, token1) = join_client(addr, "Guest", "deck_b");
    c0.send_start_match().unwrap();
    wait_for(&mut c0, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::MatchStarted { .. })
    });
    wait_for(&mut c1, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::MatchStarted { .. })
    });

    // Disconnect seat 1, then advance the match while seat 1 is offline.
    c1.disconnect();
    wait_for(
        &mut c0,
        TIMEOUT,
        |e| matches!(e, ClientNetEvent::PeerDisconnected { seat } if *seat == seat1),
    );
    c0.send_command_json(r#"{"action":"missed_while_offline"}"#)
        .unwrap();
    wait_for(&mut c0, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Snapshot { .. })
    });

    // Reconnect seat 1 with its real token and confirm catch-up + isolation.
    let mut c1_re = LiveTcpClient::connect_with_timeout(addr, TIMEOUT).unwrap();
    c1_re.send_reconnect(seat1, &token1).unwrap();
    let catchup = wait_for(&mut c1_re, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Reconnected { .. })
    });
    match catchup {
        ClientNetEvent::Reconnected {
            seat,
            reconnect_token,
            match_started,
            snapshot_json: Some(snap),
            ..
        } => {
            assert_eq!(seat, seat1);
            assert_eq!(reconnect_token, token1);
            assert!(match_started);
            assert!(snap.contains("missed_while_offline"));
            assert_isolated_for_seat(&snap, seat1);
        }
        other => panic!("expected Reconnected with snapshot, got {other:?}"),
    }

    let peer_re = wait_for(
        &mut c0,
        TIMEOUT,
        |e| matches!(e, ClientNetEvent::PeerReconnected { seat } if *seat == seat1),
    );
    assert_eq!(peer_re, ClientNetEvent::PeerReconnected { seat: seat1 });

    c0.disconnect();
    c1_re.disconnect();
    server.shutdown();
}

#[test]
fn server_client_disconnect_notifies_peers_and_updates_lobby() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    let (mut c0, _, _) = join_client(addr, "Alpha", "deck_a");
    let (mut c1, seat1, _) = join_client(addr, "Beta", "deck_b");
    wait_until(TIMEOUT, || server.connected_seat_count() == 2);

    c1.disconnect();
    wait_for(
        &mut c0,
        TIMEOUT,
        |e| matches!(e, ClientNetEvent::PeerDisconnected { seat } if *seat == seat1),
    );
    let lobby_ev = wait_for(&mut c0, TIMEOUT, |e| {
        matches!(
            e,
            ClientNetEvent::LobbyUpdated(l)
                if l.seats.iter().any(|s| s.seat == seat1 && !s.connected)
        )
    });
    assert!(matches!(lobby_ev, ClientNetEvent::LobbyUpdated(_)));
    assert_eq!(server.connected_seat_count(), 1);

    c0.disconnect();
    server.shutdown();
}

#[test]
fn server_bot_stepping_fans_out_per_seat_snapshots() {
    let bot_steps_done = Arc::new(AtomicUsize::new(0));
    let cfg = ServerConfig {
        bot_step_interval: Duration::from_millis(10),
        ..ServerConfig::default()
    };
    let handler = TestPodHandler::new(2, Arc::clone(&bot_steps_done));
    let mut server =
        LiveTcpPodServer::bind_with_config(localhost_ephemeral(), cfg, handler).unwrap();
    let addr = server.local_addr();

    let (mut c0, _, _) = join_client(addr, "Human0", "deck_a");
    let (mut c1, _, _) = join_client(addr, "Human1", "deck_b");
    c0.send_start_match().unwrap();
    wait_for(&mut c0, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::MatchStarted { .. })
    });
    wait_for(&mut c1, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::MatchStarted { .. })
    });

    let s0 = wait_for(
        &mut c0,
        TIMEOUT,
        |e| matches!(e, ClientNetEvent::Snapshot { snapshot_json, .. } if snapshot_json.contains("\"bot_steps\":2")),
    );
    let s1 = wait_for(
        &mut c1,
        TIMEOUT,
        |e| matches!(e, ClientNetEvent::Snapshot { snapshot_json, .. } if snapshot_json.contains("\"bot_steps\":2")),
    );
    if let ClientNetEvent::Snapshot { snapshot_json, .. } = s0 {
        assert_isolated_for_seat(&snapshot_json, 0);
    }
    if let ClientNetEvent::Snapshot { snapshot_json, .. } = s1 {
        assert_isolated_for_seat(&snapshot_json, 1);
    }
    assert_eq!(bot_steps_done.load(Ordering::Relaxed), 2);

    c0.disconnect();
    c1.disconnect();
    server.shutdown();
}

#[test]
fn server_ping_pong_and_client_nonblocking_poll_when_empty() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    let mut client = LiveTcpClient::connect_with_timeout(addr, TIMEOUT).unwrap();
    assert!(client.poll_event().is_none());
    assert!(client.seat().is_none());

    client.send_ping(123_456).unwrap();
    let pong = wait_for(&mut client, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Pong { nonce: 123_456 })
    });
    assert_eq!(pong, ClientNetEvent::Pong { nonce: 123_456 });

    client.disconnect();
    assert!(!client.is_connected());
    server.shutdown();
}

#[test]
fn server_rejects_invalid_config_values() {
    let bad_seats = ServerConfig {
        max_seats: 5,
        ..ServerConfig::default()
    };
    assert!(
        LiveTcpPodServer::bind_with_config(
            localhost_ephemeral(),
            bad_seats,
            TestPodHandler::default()
        )
        .is_err()
    );

    let bad_payload = ServerConfig {
        max_payload_bytes: 0,
        ..ServerConfig::default()
    };
    assert!(
        LiveTcpPodServer::bind_with_config(
            localhost_ephemeral(),
            bad_payload,
            TestPodHandler::default()
        )
        .is_err()
    );

    let bad_limits = ServerLimits {
        max_concurrent_connections: 0,
        ..ServerLimits::default()
    };
    assert!(
        LiveTcpPodServer::bind_with_config_and_limits(
            localhost_ephemeral(),
            ServerConfig::default(),
            bad_limits,
            TestPodHandler::default()
        )
        .is_err()
    );
}

#[test]
fn codec_rejects_invalid_channel_id() {
    let err = encode_raw_frame(0, 99, 1, 0, b"{}", MAX_PAYLOAD_BYTES).unwrap_err();
    assert!(matches!(err, TcpNetError::InvalidChannelId { got: 99 }));

    let mut encoded =
        encode_wire_frame(0, 1, 0, &WireMessage::Ping { nonce: 5 }, MAX_PAYLOAD_BYTES).unwrap();
    encoded[7] = 42;
    let err = decode_raw_frame(&encoded, MAX_PAYLOAD_BYTES).unwrap_err();
    assert!(matches!(err, TcpNetError::InvalidChannelId { got: 42 }));

    let mut stream_buf = encoded;
    let err = try_pop_frame(&mut stream_buf, MAX_PAYLOAD_BYTES).unwrap_err();
    assert!(matches!(err, TcpNetError::InvalidChannelId { got: 42 }));
}

#[derive(Default)]
struct LeaveAwarePodHandler {
    seats: Vec<LobbySeat>,
    match_started: bool,
    oversized_snapshot: bool,
}

impl PodCommandHandler for LeaveAwarePodHandler {
    fn on_join(&mut self, seat: u8, name: String, deck_id: String) -> Result<(), String> {
        if self.seats.iter().any(|s| s.seat == seat) {
            return Err(format!("duplicate seat {seat}"));
        }
        self.seats.push(LobbySeat {
            seat,
            name,
            deck_id,
            connected: true,
            ready: false,
            is_bot: false,
        });
        self.seats.sort_by_key(|s| s.seat);
        Ok(())
    }

    fn on_leave(&mut self, seat: u8) {
        self.seats.retain(|s| s.seat != seat);
    }

    fn on_start_match(&mut self, requester_seat: u8) -> Result<(), String> {
        let host = self.seats.first().map(|s| s.seat).unwrap_or(0);
        if requester_seat != host {
            return Err(format!("only host seat {host} may start"));
        }
        self.match_started = true;
        Ok(())
    }

    fn on_command(&mut self, _seat: u8, payload_json: &str) -> Result<(), String> {
        if payload_json.contains("huge") {
            self.oversized_snapshot = true;
        }
        Ok(())
    }

    fn snapshot_json_for_seat(&self, seat: u8) -> String {
        if self.oversized_snapshot {
            format!("{{\"seat\":{seat},\"blob\":\"{}\"}}", "x".repeat(512))
        } else {
            format!("{{\"seat\":{seat}}}")
        }
    }

    fn lobby_snapshot(&self) -> LobbySnapshot {
        LobbySnapshot {
            pod_id: "leave-pod".to_string(),
            max_seats: 4,
            host_seat: self.seats.first().map(|s| s.seat),
            match_started: self.match_started,
            seats: self.seats.clone(),
        }
    }

    fn step_bots(&mut self) -> bool {
        false
    }

    fn is_match_started(&self) -> bool {
        self.match_started
    }
}

#[test]
fn server_pre_start_join_leave_churn_20_cycles_and_host_promotion() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), LeaveAwarePodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    // 20 rapid pre-start join/leave cycles must reuse slot 0 cleanly every time.
    let mut last_token = String::new();
    for cycle in 0..20 {
        let (mut c, seat, token) = join_client(addr, &format!("Churn{cycle}"), "deck");
        assert_eq!(seat, 0);
        last_token = token;
        c.send_leave().unwrap();
        c.disconnect();
        wait_until(TIMEOUT, || server.connected_seat_count() == 0);
    }

    // Old pre-start token must be invalidated once the seat was freed.
    let mut stale = LiveTcpClient::connect_with_timeout(addr, TIMEOUT).unwrap();
    stale.send_reconnect(0, &last_token).unwrap();
    let err = wait_for(&mut stale, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Error { .. })
    });
    assert!(matches!(err, ClientNetEvent::Error { message } if message.contains("token")));
    stale.disconnect();

    // Host leaving pre-start promotes next seated human.
    let (mut h0, s0, _) = join_client(addr, "Host0", "deck_a");
    let (mut h1, s1, _) = join_client(addr, "Guest1", "deck_b");
    assert_eq!((s0, s1), (0, 1));
    h0.disconnect();
    let promoted = wait_for(
        &mut h1,
        TIMEOUT,
        |e| matches!(e, ClientNetEvent::LobbyUpdated(l) if l.host_seat == Some(1)),
    );
    assert!(matches!(
        promoted,
        ClientNetEvent::LobbyUpdated(l) if l.host_seat == Some(1) && l.seats.len() == 1
    ));

    h1.disconnect();
    server.shutdown();
}

#[test]
fn server_enforces_unauth_connection_cap_and_idle_timeout() {
    let limits = ServerLimits {
        max_concurrent_connections: 2,
        unauth_idle_timeout: Duration::from_millis(500),
    };
    let mut server = LiveTcpPodServer::bind_with_config_and_limits(
        localhost_ephemeral(),
        ServerConfig::default(),
        limits,
        TestPodHandler::default(),
    )
    .expect("bind failed");
    let addr = server.local_addr();

    // Hold 2 partial-frame unauthenticated connections (hits cap = 2).
    let mut slow1 = TcpStream::connect_timeout(&addr, TIMEOUT).unwrap();
    let mut slow2 = TcpStream::connect_timeout(&addr, TIMEOUT).unwrap();
    slow1.set_read_timeout(Some(TIMEOUT)).unwrap();
    slow2.set_read_timeout(Some(TIMEOUT)).unwrap();
    slow1.write_all(b"EFNT\x01\x00\xff\x03\x01\x00").unwrap();
    slow2.write_all(b"EFNT\x01\x00\xff\x03\x01\x00").unwrap();

    // Give reactor a moment to accept both slowloris sockets.
    std::thread::sleep(Duration::from_millis(30));

    // A 3rd connection while at cap must be dropped promptly.
    if let Ok(mut excess) = TcpStream::connect_timeout(&addr, TIMEOUT) {
        excess
            .set_read_timeout(Some(Duration::from_millis(300)))
            .unwrap();
        let mut buf = [0u8; 64];
        let res = excess.read(&mut buf);
        let closed = match &res {
            Ok(0) => true,
            Err(e) => matches!(
                e.kind(),
                std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::BrokenPipe
                    | std::io::ErrorKind::UnexpectedEof
            ),
            Ok(_) => false,
        };
        assert!(
            closed,
            "excess connection above cap must be rejected (got {res:?})"
        );
    }

    // Wait for unauth_idle_timeout to reap the two partial-frame sockets.
    std::thread::sleep(Duration::from_millis(700));
    let (mut legit, seat, _) = join_client(addr, "Legit", "deck");
    assert_eq!(seat, 0);

    legit.disconnect();
    server.shutdown();
}

#[test]
fn server_rejects_invalid_channel_and_non_monotonic_seq() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    // 1. Bogus channel ID (99) rejected fail-closed.
    {
        let mut raw = TcpStream::connect_timeout(&addr, TIMEOUT).unwrap();
        raw.set_read_timeout(Some(TIMEOUT)).unwrap();
        let payload = serde_json::to_vec(&WireMessage::Ping { nonce: 1 }).unwrap();
        let mut bad = vec![0u8; HEADER_LEN + payload.len()];
        bad[0..4].copy_from_slice(&FRAME_MAGIC);
        bad[4..6].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
        bad[6] = SERVER_SEAT_ID;
        bad[7] = 99;
        bad[8..16].copy_from_slice(&1u64.to_le_bytes());
        bad[24..28].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        bad[HEADER_LEN..].copy_from_slice(&payload);
        raw.write_all(&bad).unwrap();
        let mut resp = [0u8; 512];
        let n = raw.read(&mut resp).unwrap();
        let frame = decode_wire_frame(&resp[..n], MAX_PAYLOAD_BYTES).unwrap();
        assert!(
            matches!(frame.message, WireMessage::Error { message } if message.contains("channel"))
        );
    }

    // 2. Replayed seq and decreasing seq rejected fail-closed.
    for (label, second_seq) in [("replay", 1u64), ("decreasing", 0u64)] {
        let mut raw = TcpStream::connect_timeout(&addr, TIMEOUT).unwrap();
        raw.set_read_timeout(Some(TIMEOUT)).unwrap();
        let f1 = encode_wire_frame(
            SERVER_SEAT_ID,
            1,
            0,
            &WireMessage::Ping { nonce: 10 },
            MAX_PAYLOAD_BYTES,
        )
        .unwrap();
        raw.write_all(&f1).unwrap();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 512];
        let n = raw.read(&mut chunk).unwrap();
        buf.extend_from_slice(&chunk[..n]);
        let pong = try_pop_frame(&mut buf, MAX_PAYLOAD_BYTES).unwrap().unwrap();
        assert!(matches!(pong.message, WireMessage::Pong { nonce: 10 }));

        let f2 = encode_wire_frame(
            SERVER_SEAT_ID,
            second_seq,
            0,
            &WireMessage::Ping { nonce: 11 },
            MAX_PAYLOAD_BYTES,
        )
        .unwrap();
        raw.write_all(&f2).unwrap();
        let n2 = raw.read(&mut chunk).unwrap();
        buf.extend_from_slice(&chunk[..n2]);
        let err_frame = try_pop_frame(&mut buf, MAX_PAYLOAD_BYTES).unwrap().unwrap();
        assert!(
            matches!(err_frame.message, WireMessage::Error { ref message } if message.contains("monotonic")),
            "{label} expected monotonic error, got {:?}",
            err_frame.message
        );
    }

    server.shutdown();
}

#[test]
fn server_discards_pipelined_pre_error_frames_in_batch() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), LeaveAwarePodHandler::default())
        .expect("bind failed");
    let addr = server.local_addr();

    let mut batch = encode_wire_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &WireMessage::Join {
            name: "BatchAttacker".to_string(),
            deck_id: "deck".to_string(),
        },
        MAX_PAYLOAD_BYTES,
    )
    .unwrap();
    batch.extend_from_slice(b"BAD!garbage");

    let mut raw = TcpStream::connect_timeout(&addr, TIMEOUT).unwrap();
    raw.set_read_timeout(Some(TIMEOUT)).unwrap();
    raw.write_all(&batch).unwrap();
    raw.flush().unwrap();

    let mut resp = [0u8; 512];
    let n = raw.read(&mut resp).unwrap();
    let frame = decode_wire_frame(&resp[..n], MAX_PAYLOAD_BYTES).unwrap();
    assert!(matches!(frame.message, WireMessage::Error { .. }));

    // The pipelined Join MUST NOT have executed.
    assert_eq!(server.connected_seat_count(), 0);
    assert!(server.rejected_frame_count() >= 1);

    // Seat 0 must still be completely free for a legitimate player.
    let (mut legit, seat, _) = join_client(addr, "Legit", "deck");
    assert_eq!(seat, 0);
    legit.disconnect();
    server.shutdown();
}

#[test]
fn server_emits_error_on_oversized_outbound_frame() {
    let cfg = ServerConfig {
        max_payload_bytes: 384,
        ..ServerConfig::default()
    };
    let mut server = LiveTcpPodServer::bind_with_config(
        localhost_ephemeral(),
        cfg,
        LeaveAwarePodHandler::default(),
    )
    .expect("bind failed");
    let addr = server.local_addr();

    let mut c0 = LiveTcpClient::connect_with_max_payload(addr, TIMEOUT, 384).unwrap();
    c0.send_join("Host", "deck").unwrap();
    wait_for(&mut c0, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Connected { seat: 0, .. })
    });
    c0.send_start_match().unwrap();
    wait_for(&mut c0, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::MatchStarted { .. })
    });

    c0.send_command_json(r#"{"action":"huge"}"#).unwrap();
    let ev = wait_for(&mut c0, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Error { .. })
    });
    assert!(
        matches!(ev, ClientNetEvent::Error { ref message } if message.contains("outbound frame encoding failed")),
        "expected explicit outbound encoding error, got {ev:?}"
    );
    wait_until(TIMEOUT, || !c0.is_connected());
    server.shutdown();
}

#[test]
fn showcase_loopback_four_client_and_json_roundtrip() {
    let report = run_commander_tcp_net_showcase().expect("showcase failed");
    assert_eq!(report.joined_seats, 4);
    assert_eq!(report.commands_processed, 1);
    assert_eq!(report.snapshots_verified, 9);
    assert_eq!(report.peer_disconnect_events, 3);
    assert_eq!(report.peer_reconnect_events, 3);
    assert!(report.per_seat_isolation_verified);
    assert!(report.disconnect_reconnect_verified);
    assert!(report.clean_shutdown);
    assert_ne!(report.outcome_digest, 0);

    let json = run_commander_tcp_net_showcase_json().expect("showcase json failed");
    let decoded: CommanderTcpNetShowcaseReport = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, report);
}

#[test]
fn errors_and_showcase_snapshot_are_ascii_only_and_deterministic() {
    let errors = [
        TcpNetError::FrameTooShort { actual: 4, min: 36 },
        TcpNetError::BadMagic { got: *b"NOPE" },
        TcpNetError::UnsupportedVersion {
            expected: 1,
            got: 2,
        },
        TcpNetError::InvalidSeatId { got: 9 },
        TcpNetError::InvalidChannelId { got: 9 },
        TcpNetError::PayloadTooLarge {
            actual: 128,
            max: 64,
        },
        TcpNetError::TruncatedPayload {
            expected: 32,
            actual: 10,
        },
        TcpNetError::ChecksumMismatch {
            expected: 1,
            actual: 2,
        },
        TcpNetError::InvalidJson(serde_json::from_str::<serde_json::Value>("{").unwrap_err()),
        TcpNetError::Protocol("bad frame".to_owned()),
        TcpNetError::NotConnected,
    ];
    for err in errors {
        let msg = err.to_string();
        assert!(msg.is_ascii(), "non-ASCII TcpNetError: {msg}");
    }

    let j1 = run_commander_tcp_net_showcase_json().expect("showcase json 1");
    let j2 = run_commander_tcp_net_showcase_json().expect("showcase json 2");
    assert!(j1.is_ascii(), "showcase JSON contains non-ASCII");
    assert_eq!(j1, j2);
}

#[derive(Default)]
struct RematchTestPodHandler {
    seats: Vec<LobbySeat>,
    match_started: bool,
    match_finished: bool,
    match_number: u32,
}

impl PodCommandHandler for RematchTestPodHandler {
    fn on_join(&mut self, seat: u8, name: String, deck_id: String) -> Result<(), String> {
        self.seats.push(LobbySeat {
            seat,
            name,
            deck_id,
            connected: true,
            ready: false,
            is_bot: false,
        });
        Ok(())
    }

    fn on_start_match(&mut self, requester_seat: u8) -> Result<(), String> {
        if requester_seat != 0 {
            return Err("only seat 0 may start".to_owned());
        }
        self.match_started = true;
        self.match_finished = false;
        self.match_number = 1;
        Ok(())
    }

    fn on_request_rematch(&mut self, requester_seat: u8) -> Result<(), String> {
        if !self.match_started || !self.match_finished {
            return Err("cannot rematch before current match finishes".to_owned());
        }
        if requester_seat != 0 {
            return Err("only seat 0 may request rematch".to_owned());
        }
        self.match_finished = false;
        self.match_number = self.match_number.saturating_add(1);
        Ok(())
    }

    fn on_command(&mut self, _seat: u8, payload_json: &str) -> Result<(), String> {
        if payload_json.contains("finish") {
            self.match_finished = true;
        }
        Ok(())
    }

    fn snapshot_json_for_seat(&self, seat: u8) -> String {
        serde_json::json!({
            "seat": seat,
            "match_number": self.match_number,
        })
        .to_string()
    }

    fn lobby_snapshot(&self) -> LobbySnapshot {
        LobbySnapshot {
            pod_id: "rematch-pod".to_owned(),
            max_seats: 4,
            host_seat: self.seats.first().map(|s| s.seat),
            match_started: self.match_started,
            seats: self.seats.clone(),
        }
    }

    fn step_bots(&mut self) -> bool {
        false
    }

    fn is_match_started(&self) -> bool {
        self.match_started
    }
}

#[test]
fn codec_request_rematch_roundtrip_and_channel() {
    let msg = WireMessage::RequestRematch;
    assert_eq!(msg.channel_id(), CHANNEL_CONTROL);
    let bytes = encode_wire_frame(0, 42, 0, &msg, MAX_PAYLOAD_BYTES).expect("encode rematch");
    let mut buf = bytes;
    let frame = try_pop_frame(&mut buf, MAX_PAYLOAD_BYTES)
        .expect("decode rematch")
        .expect("complete frame");
    assert_eq!(frame.header.seat_id, 0);
    assert_eq!(frame.header.seq, 42);
    assert_eq!(frame.header.channel_id, CHANNEL_CONTROL);
    assert_eq!(frame.message, WireMessage::RequestRematch);
    assert!(buf.is_empty());
}

#[test]
fn server_rematch_requires_host_and_finished_match_and_fans_out_match_started() {
    let mut server =
        LiveTcpPodServer::bind(localhost_ephemeral(), RematchTestPodHandler::default())
            .expect("bind rematch server");
    let addr = server.local_addr();

    let mut host = LiveTcpClient::connect(addr).expect("connect host");
    host.send_join("Host", "astral-express").unwrap();
    wait_for(&mut host, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Connected { seat: 0, .. })
    });

    let mut guest = LiveTcpClient::connect(addr).expect("connect guest");
    guest.send_join("Guest", "penacony-reverie").unwrap();
    wait_for(&mut guest, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Connected { seat: 1, .. })
    });

    host.send_start_match().unwrap();
    wait_for(&mut host, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::MatchStarted { .. })
    });
    wait_for(&mut guest, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::MatchStarted { .. })
    });

    // Non-host rematch fails closed with CommandRejected.
    guest.send_request_rematch().unwrap();
    let rej_guest = wait_for(&mut guest, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    });
    assert!(
        matches!(rej_guest, ClientNetEvent::CommandRejected { ref reason } if reason.contains("only host seat 0")),
        "unexpected non-host rejection: {rej_guest:?}"
    );

    // Host rematch before match completion fails closed with CommandRejected.
    host.send_request_rematch().unwrap();
    let rej_early = wait_for(&mut host, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    });
    assert!(
        matches!(rej_early, ClientNetEvent::CommandRejected { ref reason } if reason.contains("before current match finishes")),
        "unexpected pre-finish rejection: {rej_early:?}"
    );

    // Finish match, then host rematch succeeds and fans out MatchStarted (match_number == 2) to all.
    host.send_command_json(r#"{"cmd":"finish"}"#).unwrap();
    wait_for(&mut host, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Snapshot { .. })
    });
    host.send_request_rematch().unwrap();
    let host_ev = wait_for(&mut host, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::MatchStarted { .. })
    });
    let guest_ev = wait_for(&mut guest, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::MatchStarted { .. })
    });
    assert!(
        matches!(host_ev, ClientNetEvent::MatchStarted { ref snapshot_json } if snapshot_json.contains("\"match_number\":2")),
        "expected host rematch snapshot with match_number 2, got {host_ev:?}"
    );
    assert!(
        matches!(guest_ev, ClientNetEvent::MatchStarted { ref snapshot_json } if snapshot_json.contains("\"match_number\":2")),
        "expected guest rematch snapshot with match_number 2, got {guest_ev:?}"
    );

    server.shutdown();
}

#[test]
fn codec_politics_roundtrip_and_channel() {
    let payload =
        r#"{"kind":"propose_deal","deal_id":1,"target_seat":1,"summary":"truce","turns":2}"#
            .to_owned();
    let msg = WireMessage::PoliticsAction {
        payload_json: payload.clone(),
    };
    assert_eq!(msg.channel_id(), CHANNEL_CONTROL);
    let mut buf = encode_wire_frame(0, 51, 0, &msg, MAX_PAYLOAD_BYTES).expect("encode politics");
    let frame = try_pop_frame(&mut buf, MAX_PAYLOAD_BYTES)
        .expect("decode politics")
        .expect("complete frame");
    assert_eq!(frame.header.channel_id, CHANNEL_CONTROL);
    assert_eq!(frame.message, msg);

    let bcast = WireMessage::PoliticsBroadcast {
        from_seat: 2,
        payload_json: payload,
    };
    assert_eq!(bcast.channel_id(), CHANNEL_CONTROL);
    let mut bbuf =
        encode_wire_frame(SERVER_SEAT_ID, 52, 0, &bcast, MAX_PAYLOAD_BYTES).expect("encode bcast");
    let bframe = try_pop_frame(&mut bbuf, MAX_PAYLOAD_BYTES)
        .expect("decode bcast")
        .expect("complete bcast");
    assert_eq!(bframe.message, bcast);
}

#[test]
fn server_politics_broadcasts_auth_seat_and_rejects_bad_payloads() {
    let mut server = LiveTcpPodServer::bind(localhost_ephemeral(), TestPodHandler::default())
        .expect("bind politics server");
    let addr = server.local_addr();

    let mut clients = Vec::new();
    for seat in 0..4u8 {
        let mut c = LiveTcpClient::connect(addr).expect("connect client");
        c.send_join(format!("P{}", seat + 1), "astral-express")
            .unwrap();
        wait_for(
            &mut c,
            TIMEOUT,
            |e| matches!(e, ClientNetEvent::Connected { seat: s, .. } if *s == seat),
        );
        clients.push(c);
    }

    // Malformed / non-object JSON fails closed with CommandRejected.
    clients[0].send_politics_action("not-json").unwrap();
    let rej_bad = wait_for(&mut clients[0], TIMEOUT, |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    });
    assert!(
        matches!(rej_bad, ClientNetEvent::CommandRejected { ref reason } if reason.contains("JSON object")),
        "unexpected bad payload rejection: {rej_bad:?}"
    );
    clients[0].send_politics_action("[1,2,3]").unwrap();
    let rej_arr = wait_for(&mut clients[0], TIMEOUT, |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    });
    assert!(matches!(rej_arr, ClientNetEvent::CommandRejected { .. }));

    // Unauthenticated client sending PoliticsAction is disconnected/rejected.
    let mut unauth = TcpStream::connect(addr).expect("connect unauth");
    unauth.set_read_timeout(Some(TIMEOUT)).unwrap();
    let frame = encode_wire_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &WireMessage::PoliticsAction {
            payload_json: r#"{"kind":"toggle_goad","target_seat":0}"#.to_owned(),
        },
        MAX_PAYLOAD_BYTES,
    )
    .unwrap();
    unauth.write_all(&frame).unwrap();
    let mut resp = [0u8; 512];
    let n = unauth.read(&mut resp).unwrap_or(0);
    assert!(
        n == 0 || String::from_utf8_lossy(&resp[..n]).contains("must join"),
        "expected unauth rejection or close"
    );

    // Authenticated Seat 2 broadcasts valid JSON; all 4 seats receive from_seat == 2.
    let payload =
        r#"{"kind":"propose_deal","deal_id":7,"target_seat":3,"summary":"truce","turns":2}"#;
    clients[2].send_politics_action(payload).unwrap();
    for c in &mut clients {
        let ev = wait_for(c, TIMEOUT, |e| {
            matches!(e, ClientNetEvent::PoliticsBroadcast { .. })
        });
        assert!(
            matches!(
                ev,
                ClientNetEvent::PoliticsBroadcast {
                    from_seat: 2,
                    payload_json: ref pj
                } if pj == payload
            ),
            "expected auth broadcast from seat 2, got {ev:?}"
        );
    }

    server.shutdown();
}
