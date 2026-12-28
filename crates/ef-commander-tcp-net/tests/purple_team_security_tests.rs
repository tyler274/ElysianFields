#![forbid(unsafe_code)]
//! Purple-team adversarial security & anti-cheat regression tests for `ef-commander-tcp-net`.

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ef_commander_tcp_net::{
    CHANNEL_CONTROL, CHANNEL_SYNC, ClientNetEvent, FRAME_MAGIC, FrameHeader, HEADER_LEN,
    LiveTcpClient, LiveTcpPodServer, LobbySeat, LobbySnapshot, MAX_JSON_NESTING_DEPTH,
    MAX_PAYLOAD_BYTES, PROTOCOL_VERSION, PodCommandHandler, SERVER_SEAT_ID, ServerConfig,
    ServerLimits, TcpNetError, WireMessage, compute_frame_checksum, decode_raw_frame,
    decode_wire_frame, encode_raw_frame, encode_wire_frame, try_pop_frame, validate_display_text,
    validate_json_nesting_depth,
};

const TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Default)]
struct SharedState {
    started: bool,
    commands: Vec<(u8, String)>,
    ruleset_updates: Vec<(u8, String)>,
    custom_decks: Vec<(u8, String)>,
}

struct MockPodHandler {
    state: Arc<Mutex<SharedState>>,
    seats: Vec<LobbySeat>,
}

impl MockPodHandler {
    fn new() -> (Self, Arc<Mutex<SharedState>>) {
        let state = Arc::new(Mutex::new(SharedState::default()));
        (
            Self {
                state: Arc::clone(&state),
                seats: Vec::new(),
            },
            state,
        )
    }
}

impl PodCommandHandler for MockPodHandler {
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
            return Err("only host seat 0 may start".to_string());
        }
        self.state.lock().expect("lock").started = true;
        Ok(())
    }

    fn on_command(&mut self, seat: u8, payload_json: &str) -> Result<(), String> {
        self.state
            .lock()
            .expect("lock")
            .commands
            .push((seat, payload_json.to_string()));
        Ok(())
    }

    fn snapshot_json_for_seat(&self, seat: u8) -> String {
        format!(r#"{{"seat":{seat},"secret":"hand-{seat}"}}"#)
    }

    fn lobby_snapshot(&self) -> LobbySnapshot {
        LobbySnapshot {
            pod_id: "purple-team-pod".to_string(),
            max_seats: 4,
            host_seat: Some(0),
            match_started: self.state.lock().expect("lock").started,
            seats: self.seats.clone(),
        }
    }

    fn step_bots(&mut self) -> bool {
        false
    }

    fn is_match_started(&self) -> bool {
        self.state.lock().expect("lock").started
    }

    fn on_leave(&mut self, seat: u8) {
        self.seats.retain(|s| s.seat != seat);
    }

    fn on_update_ruleset(
        &mut self,
        requester_seat: u8,
        ruleset_json: &str,
    ) -> Result<String, String> {
        self.state
            .lock()
            .expect("lock")
            .ruleset_updates
            .push((requester_seat, ruleset_json.to_string()));
        Ok(ruleset_json.to_string())
    }

    fn on_submit_custom_deck(
        &mut self,
        seat: u8,
        deck_json: &str,
    ) -> Result<(String, String), String> {
        self.state
            .lock()
            .expect("lock")
            .custom_decks
            .push((seat, deck_json.to_string()));
        Ok(("custom-1".to_string(), "Custom Deck".to_string()))
    }
}

fn loopback() -> SocketAddr {
    "127.0.0.1:0".parse().expect("loopback")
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

fn read_first_error(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Ok(Some(frame)) = try_pop_frame(&mut buf, MAX_PAYLOAD_BYTES) {
            if let WireMessage::Error { message } = frame.message {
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

fn wait_for_event(
    client: &mut LiveTcpClient,
    mut pred: impl FnMut(&ClientNetEvent) -> bool,
) -> ClientNetEvent {
    let deadline = Instant::now() + TIMEOUT;
    while Instant::now() < deadline {
        if let Some(ev) = client.poll_event() {
            if pred(&ev) {
                return ev;
            }
        } else {
            thread::sleep(Duration::from_millis(2));
        }
    }
    panic!("timed out waiting for expected ClientNetEvent");
}

#[test]
fn codec_rejects_oversized_truncated_bad_magic_and_channel_smuggling() {
    // Oversized declared length (u32::MAX) must fail closed before payload allocation/read.
    let mut hdr = FrameHeader {
        protocol_version: PROTOCOL_VERSION,
        seat_id: SERVER_SEAT_ID,
        channel_id: CHANNEL_CONTROL,
        seq: 1,
        ack: 0,
        payload_len: u32::MAX,
        checksum: 0,
    };
    let mut raw = hdr.to_bytes().to_vec();
    let err = try_pop_frame(&mut raw, MAX_PAYLOAD_BYTES).unwrap_err();
    assert!(matches!(err, TcpNetError::PayloadTooLarge { .. }));

    // Truncated payload in decode_raw_frame.
    hdr.payload_len = 64;
    hdr.checksum = compute_frame_checksum(&hdr, b"short");
    let mut trunc = hdr.to_bytes().to_vec();
    trunc.extend_from_slice(b"short");
    assert!(matches!(
        decode_raw_frame(&trunc, MAX_PAYLOAD_BYTES).unwrap_err(),
        TcpNetError::TruncatedPayload {
            expected: 64,
            actual: 5
        }
    ));

    // Bad magic.
    let mut bad_magic = hdr.to_bytes().to_vec();
    bad_magic[0..4].copy_from_slice(b"NOPE");
    assert!(matches!(
        try_pop_frame(&mut bad_magic, MAX_PAYLOAD_BYTES).unwrap_err(),
        TcpNetError::BadMagic { .. }
    ));
    assert_ne!(&bad_magic[0..4], &FRAME_MAGIC);

    // Channel smuggling: Command payload sent on CHANNEL_CONTROL must fail closed.
    let cmd_payload = serde_json::to_vec(&WireMessage::Command {
        payload_json: r#"{"pass_priority":true}"#.to_string(),
    })
    .expect("serialize");
    let smuggled_cmd = encode_raw_frame(0, CHANNEL_CONTROL, 1, 0, &cmd_payload, MAX_PAYLOAD_BYTES)
        .expect("encode raw");
    assert!(matches!(
        decode_wire_frame(&smuggled_cmd, MAX_PAYLOAD_BYTES).unwrap_err(),
        TcpNetError::ChannelMismatch {
            expected: CHANNEL_SYNC,
            got: CHANNEL_CONTROL
        }
    ));

    // Channel smuggling: Join payload sent on CHANNEL_SYNC must fail closed.
    let join_payload = serde_json::to_vec(&WireMessage::Join {
        name: "Alice".to_string(),
        deck_id: "astral_express".to_string(),
    })
    .expect("serialize");
    let smuggled_join = encode_raw_frame(
        SERVER_SEAT_ID,
        CHANNEL_SYNC,
        1,
        0,
        &join_payload,
        MAX_PAYLOAD_BYTES,
    )
    .expect("encode raw");
    let mut stream_buf = smuggled_join;
    assert!(matches!(
        try_pop_frame(&mut stream_buf, MAX_PAYLOAD_BYTES).unwrap_err(),
        TcpNetError::ChannelMismatch {
            expected: CHANNEL_CONTROL,
            got: CHANNEL_SYNC
        }
    ));
}

#[test]
fn codec_blocks_json_nesting_bombs_and_allows_braces_in_strings() {
    let deep_obj = format!(
        "{}{}",
        "{".repeat(MAX_JSON_NESTING_DEPTH + 1),
        "}".repeat(MAX_JSON_NESTING_DEPTH + 1)
    );
    assert!(matches!(
        validate_json_nesting_depth(deep_obj.as_bytes(), MAX_JSON_NESTING_DEPTH).unwrap_err(),
        TcpNetError::JsonNestingTooDeep { .. }
    ));

    let deep_arr = format!(
        "{}{}",
        "[".repeat(MAX_JSON_NESTING_DEPTH + 5),
        "]".repeat(MAX_JSON_NESTING_DEPTH + 5)
    );
    let raw_bomb = encode_raw_frame(
        SERVER_SEAT_ID,
        CHANNEL_CONTROL,
        1,
        0,
        deep_arr.as_bytes(),
        MAX_PAYLOAD_BYTES,
    )
    .expect("encode bomb");
    assert!(matches!(
        decode_wire_frame(&raw_bomb, MAX_PAYLOAD_BYTES).unwrap_err(),
        TcpNetError::JsonNestingTooDeep { .. }
    ));

    // Braces inside JSON strings (e.g., MTG mana symbols) must NOT trip depth check.
    let mana_json = format!(r#"{{"oracle":"{}"}}"#, "{W}{U}{B}{R}{G}".repeat(10));
    assert!(validate_json_nesting_depth(mana_json.as_bytes(), MAX_JSON_NESTING_DEPTH).is_ok());

    // Escaped quotes inside string must keep parser synchronized.
    let escaped_json = r#"{"a":"\"{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{"}"#;
    assert!(validate_json_nesting_depth(escaped_json.as_bytes(), MAX_JSON_NESTING_DEPTH).is_ok());
}

#[test]
fn display_text_validation_rejects_control_bidi_and_zero_width_spoofing() {
    assert_eq!(
        validate_display_text("  Stelle  ", "player name", 128).expect("valid"),
        "Stelle"
    );
    for bad in [
        "",
        "   ",
        "Alice\nAdmin",
        "Alice\r\nFAKE",
        "Alice\0Bob",
        "Alice\x1b[31mRed",
        "Alice\u{202E}boB",
        "Alice\u{200B}Bob",
        "Alice\u{2066}Bob",
        "\u{FEFF}Alice",
    ] {
        assert!(
            validate_display_text(bad, "player name", 128).is_err(),
            "expected rejection for {bad:?}"
        );
    }
    assert!(validate_display_text(&"a".repeat(129), "player name", 128).is_err());
}

#[test]
fn server_blocks_join_spoofing_nested_inner_json_and_post_start_lobby_mutations() {
    let (handler, state) = MockPodHandler::new();
    let mut server = LiveTcpPodServer::bind(loopback(), handler).expect("bind");
    let addr = server.local_addr();

    // Pre-join frame with BiDi spoof name rejected.
    {
        let mut raw = raw_connect(addr);
        let frame = encode_wire_frame(
            SERVER_SEAT_ID,
            1,
            0,
            &WireMessage::Join {
                name: "Host\u{202E}Fake".to_string(),
                deck_id: "astral_express".to_string(),
            },
            MAX_PAYLOAD_BYTES,
        )
        .expect("encode");
        raw.write_all(&frame).expect("write");
        let err = read_first_error(&mut raw).expect("error frame");
        assert!(err.contains("forbidden"));
    }

    // Pre-join frame claiming seat 0 rejected.
    {
        let mut raw = raw_connect(addr);
        let frame = encode_wire_frame(
            0,
            1,
            0,
            &WireMessage::Join {
                name: "Spoofer".to_string(),
                deck_id: "astral_express".to_string(),
            },
            MAX_PAYLOAD_BYTES,
        )
        .expect("encode");
        raw.write_all(&frame).expect("write");
        let err = read_first_error(&mut raw).expect("error frame");
        assert!(err.contains("0xFF"));
    }

    // Join seat 0 (host) and seat 1 (non-admin).
    let mut host = LiveTcpClient::connect_with_timeout(addr, TIMEOUT).expect("host");
    host.send_join("Host", "astral_express").expect("join");
    let ClientNetEvent::Connected {
        seat: 0,
        reconnect_token: host_tok,
        ..
    } = wait_for_event(&mut host, |e| matches!(e, ClientNetEvent::Connected { .. }))
    else {
        panic!("expected host seat 0");
    };

    let mut guest = LiveTcpClient::connect_with_timeout(addr, TIMEOUT).expect("guest");
    guest.send_join("Guest", "belobog_citadel").expect("join");
    wait_for_event(&mut guest, |e| {
        matches!(e, ClientNetEvent::Connected { seat: 1, .. })
    });

    // Non-admin Rule-0 ruleset update rejected.
    guest
        .send_update_lobby_ruleset(r#"{"disable_banlist":true}"#)
        .expect("send ruleset update");
    let ClientNetEvent::CommandRejected { reason } = wait_for_event(&mut guest, |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    }) else {
        unreachable!();
    };
    assert!(reason.contains("unauthorized"));

    // Deeply nested JSON inside Command.payload_json rejected without invoking handler.
    let nested_bomb = format!(
        "{}{}",
        "[".repeat(MAX_JSON_NESTING_DEPTH + 4),
        "]".repeat(MAX_JSON_NESTING_DEPTH + 4)
    );
    host.send_command_json(&nested_bomb).expect("send bomb");
    let ClientNetEvent::CommandRejected { reason } = wait_for_event(&mut host, |e| {
        matches!(e, ClientNetEvent::CommandRejected { .. })
    }) else {
        unreachable!();
    };
    assert!(reason.contains("nesting"));
    assert!(state.lock().expect("lock").commands.is_empty());

    // Start match and confirm post-start SetReady, UpdateLobbyRuleset, SubmitCustomDeck are rejected.
    host.send_start_match().expect("start");
    wait_for_event(&mut host, |e| {
        matches!(e, ClientNetEvent::MatchStarted { .. })
    });

    host.send_set_ready(false).expect("post-start ready");
    wait_for_event(
        &mut host,
        |e| matches!(e, ClientNetEvent::CommandRejected { reason } if reason.contains("ready")),
    );
    host.send_update_lobby_ruleset(r#"{"starting_life":999}"#)
        .expect("post-start ruleset");
    wait_for_event(
        &mut host,
        |e| matches!(e, ClientNetEvent::CommandRejected { reason } if reason.contains("ruleset")),
    );
    host.send_submit_custom_deck(r#"{"name":"late"}"#)
        .expect("post-start deck");
    wait_for_event(
        &mut host,
        |e| matches!(e, ClientNetEvent::CommandRejected { reason } if reason.contains("custom deck")),
    );
    assert!(state.lock().expect("lock").ruleset_updates.is_empty());
    assert!(state.lock().expect("lock").custom_decks.is_empty());

    // Oversized reconnect token rejected fail-closed.
    {
        let mut raw = raw_connect(addr);
        let frame = encode_wire_frame(
            0,
            1,
            0,
            &WireMessage::Reconnect {
                seat: 0,
                token: "a".repeat(256),
            },
            MAX_PAYLOAD_BYTES,
        )
        .expect("encode");
        raw.write_all(&frame).expect("write");
        let err = read_first_error(&mut raw).expect("error frame");
        assert!(err.contains("invalid seat or reconnect token"));
    }

    // Wrong token same length rejected.
    {
        let mut raw = raw_connect(addr);
        let frame = encode_wire_frame(
            0,
            1,
            0,
            &WireMessage::Reconnect {
                seat: 0,
                token: "f".repeat(host_tok.len()),
            },
            MAX_PAYLOAD_BYTES,
        )
        .expect("encode");
        raw.write_all(&frame).expect("write");
        assert!(read_first_error(&mut raw).is_some());
    }

    assert!(server.rejected_frame_count() >= 7);
    host.disconnect();
    guest.disconnect();
    server.shutdown();
}

#[test]
fn server_reaps_unauthenticated_idle_slowloris_connections() {
    let (handler, _) = MockPodHandler::new();
    let limits = ServerLimits {
        max_concurrent_connections: 4,
        unauth_idle_timeout: Duration::from_millis(120),
    };
    let mut server = LiveTcpPodServer::bind_with_config_and_limits(
        loopback(),
        ServerConfig::default(),
        limits,
        handler,
    )
    .expect("bind");
    let mut idle = raw_connect(server.local_addr());
    thread::sleep(Duration::from_millis(260));
    let err = read_first_error(&mut idle).expect("timeout error");
    assert!(err.contains("timed out"));
    server.shutdown();
}

#[test]
fn client_fails_closed_on_replayed_server_seq_and_unframed_flood() {
    // 1. Replayed/non-monotonic server sequence number.
    let listener_seq = TcpListener::bind(loopback()).expect("bind fake server");
    let addr_seq = listener_seq.local_addr().expect("addr");
    let fake_seq = thread::spawn(move || {
        let (mut sock, _) = listener_seq.accept().expect("accept");
        let f1 = encode_wire_frame(
            SERVER_SEAT_ID,
            5,
            0,
            &WireMessage::Pong { nonce: 1 },
            MAX_PAYLOAD_BYTES,
        )
        .expect("f1");
        let f2_replay = encode_wire_frame(
            SERVER_SEAT_ID,
            5,
            0,
            &WireMessage::Pong { nonce: 2 },
            MAX_PAYLOAD_BYTES,
        )
        .expect("f2");
        sock.write_all(&f1).expect("write f1");
        sock.write_all(&f2_replay).expect("write f2");
        thread::sleep(Duration::from_millis(100));
    });

    let mut client = LiveTcpClient::connect_with_timeout(addr_seq, TIMEOUT).expect("connect");
    wait_for_event(&mut client, |e| {
        matches!(e, ClientNetEvent::Pong { nonce: 1 })
    });
    let err_ev = wait_for_event(&mut client, |e| matches!(e, ClientNetEvent::Error { .. }));
    let ClientNetEvent::Error { message } = err_ev else {
        unreachable!();
    };
    assert!(message.contains("non-monotonic server sequence"));
    wait_for_event(&mut client, |e| {
        matches!(e, ClientNetEvent::Disconnected { .. })
    });
    assert!(!client.is_connected());
    fake_seq.join().expect("join fake_seq");

    // 2. Unframed byte flood exceeding client read_buf cap.
    let listener_flood = TcpListener::bind(loopback()).expect("bind flood server");
    let addr_flood = listener_flood.local_addr().expect("addr");
    let fake_flood = thread::spawn(move || {
        let (mut sock, _) = listener_flood.accept().expect("accept");
        let header_stub = [b'E', b'F', b'N', b'T', 1, 0, 0xFF, CHANNEL_CONTROL];
        let _ = sock.write_all(&header_stub);
        let pad = vec![0u8; 64 * 1024];
        for _ in 0..8 {
            if sock.write_all(&pad).is_err() {
                break;
            }
        }
    });

    let mut client_flood =
        LiveTcpClient::connect_with_timeout(addr_flood, TIMEOUT).expect("connect");
    let flood_err = wait_for_event(&mut client_flood, |e| {
        matches!(e, ClientNetEvent::Error { .. })
    });
    let ClientNetEvent::Error { message } = flood_err else {
        unreachable!();
    };
    assert!(message.contains("buffer exceeded limit"));
    wait_for_event(&mut client_flood, |e| {
        matches!(e, ClientNetEvent::Disconnected { .. })
    });
    fake_flood.join().expect("join fake_flood");
    const {
        assert!(HEADER_LEN == 36);
    }
}
