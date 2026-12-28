#![forbid(unsafe_code)]
//! Integration QA tests for `ef-commander-tcp-net`.

use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use ef_commander_tcp_net::{
    CHANNEL_CONTROL, CHANNEL_SYNC, CLOUD_RUN_MAX_SESSION_TIMEOUT_MS, ClientNetEvent, FRAME_MAGIC,
    FrameGuardError, FrameHeader, HEADER_LEN, HEADER_PREFIX_LEN, KeepaliveConfig,
    KeepaliveConfigError, KeepaliveScheduler, LiveTcpClient, LiveTcpPodServer, LobbySeat,
    LobbySnapshot, MAX_JSON_NESTING_DEPTH, MAX_PAYLOAD_BYTES, PROTOCOL_VERSION, PodCommandHandler,
    RESUME_REPLAY_WINDOW_SIZE, ResumeCursorGuard, ResumeSeqDecision, SERVER_SEAT_ID, TcpNetError,
    WireMessage, compute_frame_checksum, decode_raw_frame, decode_wire_frame, encode_raw_frame,
    encode_wire_frame, fnv1a_64, try_pop_frame, validate_display_text,
    validate_frame_header_before_alloc, validate_json_nesting_depth,
};

const IO_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Default)]
struct QaMockHandler {
    started: bool,
    seats: Vec<LobbySeat>,
}

impl PodCommandHandler for QaMockHandler {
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
            return Err("only seat 0 may start".to_string());
        }
        self.started = true;
        Ok(())
    }

    fn on_command(&mut self, _seat: u8, _payload_json: &str) -> Result<(), String> {
        Ok(())
    }

    fn snapshot_json_for_seat(&self, seat: u8) -> String {
        format!(r#"{{"seat":{seat},"private":"hand-{seat}"}}"#)
    }

    fn lobby_snapshot(&self) -> LobbySnapshot {
        LobbySnapshot {
            pod_id: "qa-tcp-pod".to_string(),
            max_seats: 4,
            host_seat: self.seats.first().map(|s| s.seat),
            match_started: self.started,
            seats: self.seats.clone(),
        }
    }

    fn step_bots(&mut self) -> bool {
        false
    }

    fn is_match_started(&self) -> bool {
        self.started
    }
}

fn send_raw_reconnect_expect_error(
    addr: SocketAddr,
    header_seat: u8,
    req_seat: u8,
    token: String,
) -> String {
    let mut stream = TcpStream::connect_timeout(&addr, IO_TIMEOUT).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_millis(800)))
        .expect("read timeout");
    stream
        .set_write_timeout(Some(Duration::from_millis(800)))
        .expect("write timeout");
    let frame = encode_wire_frame(
        header_seat,
        1,
        0,
        &WireMessage::Reconnect {
            seat: req_seat,
            token,
        },
        MAX_PAYLOAD_BYTES,
    )
    .expect("encode reconnect");
    stream.write_all(&frame).expect("write reconnect");

    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let deadline = Instant::now() + IO_TIMEOUT;
    while Instant::now() < deadline {
        if let Ok(Some(decoded)) = try_pop_frame(&mut buf, MAX_PAYLOAD_BYTES)
            && let WireMessage::Error { message } = decoded.message
        {
            return message;
        }
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(err)
                if err.kind() == ErrorKind::WouldBlock || err.kind() == ErrorKind::TimedOut =>
            {
                break;
            }
            Err(_) => break,
        }
    }
    panic!("expected WireMessage::Error from server");
}

fn wait_for_event(
    client: &mut LiveTcpClient,
    mut pred: impl FnMut(&ClientNetEvent) -> bool,
) -> ClientNetEvent {
    let deadline = Instant::now() + IO_TIMEOUT;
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

#[test]
fn wire_frame_caps_nesting_depth_and_malformed_rejection() {
    // Exact cap accepted; cap + 1 rejected.
    let cap_payload = vec![b'a'; 128];
    let frame_ok = encode_raw_frame(0, CHANNEL_SYNC, 1, 0, &cap_payload, 128).expect("exact cap");
    let (hdr, body) = decode_raw_frame(&frame_ok, 128).expect("decode exact cap");
    assert_eq!(hdr.payload_len, 128);
    assert_eq!(body, cap_payload);

    let over_payload = vec![b'a'; 129];
    assert!(matches!(
        encode_raw_frame(0, CHANNEL_SYNC, 1, 0, &over_payload, 128),
        Err(TcpNetError::PayloadTooLarge {
            actual: 129,
            max: 128
        })
    ));

    // Streaming partial reads yield Ok(None) until complete, then leave trailing frame intact.
    let ping = encode_wire_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &WireMessage::Ping { nonce: 11 },
        MAX_PAYLOAD_BYTES,
    )
    .expect("ping");
    let pong = encode_wire_frame(
        SERVER_SEAT_ID,
        2,
        1,
        &WireMessage::Pong { nonce: 11 },
        MAX_PAYLOAD_BYTES,
    )
    .expect("pong");
    let mut stream_buf = Vec::new();
    for &b in &ping[..ping.len() - 1] {
        stream_buf.push(b);
        assert!(
            try_pop_frame(&mut stream_buf, MAX_PAYLOAD_BYTES)
                .expect("partial frame ok")
                .is_none()
        );
    }
    stream_buf.push(ping[ping.len() - 1]);
    stream_buf.extend_from_slice(&pong);
    let first = try_pop_frame(&mut stream_buf, MAX_PAYLOAD_BYTES)
        .expect("pop ping")
        .expect("complete ping");
    assert_eq!(first.message, WireMessage::Ping { nonce: 11 });
    let second = try_pop_frame(&mut stream_buf, MAX_PAYLOAD_BYTES)
        .expect("pop pong")
        .expect("complete pong");
    assert_eq!(second.message, WireMessage::Pong { nonce: 11 });
    assert!(stream_buf.is_empty());

    // Header validation errors.
    assert!(matches!(
        FrameHeader::from_bytes(&frame_ok[..HEADER_LEN - 1], 128),
        Err(TcpNetError::FrameTooShort {
            actual: 35,
            min: HEADER_LEN
        })
    ));
    let mut bad_ver = frame_ok.clone();
    bad_ver[4..6].copy_from_slice(&2u16.to_le_bytes());
    assert!(matches!(
        FrameHeader::from_bytes(&bad_ver, 128),
        Err(TcpNetError::UnsupportedVersion {
            expected: PROTOCOL_VERSION,
            got: 2
        })
    ));
    let mut bad_seat = frame_ok.clone();
    bad_seat[6] = 4;
    assert!(matches!(
        FrameHeader::from_bytes(&bad_seat, 128),
        Err(TcpNetError::InvalidSeatId { got: 4 })
    ));
    let mut bad_channel = frame_ok.clone();
    bad_channel[7] = 1;
    assert!(matches!(
        FrameHeader::from_bytes(&bad_channel, 128),
        Err(TcpNetError::InvalidChannelId { got: 1 })
    ));

    // Bit-flip in header prefix or payload fails checksum.
    let mut flipped_hdr = frame_ok.clone();
    flipped_hdr[8] ^= 0x01;
    assert!(matches!(
        decode_raw_frame(&flipped_hdr, 128),
        Err(TcpNetError::ChecksumMismatch { .. })
    ));
    let mut flipped_body = frame_ok.clone();
    flipped_body[HEADER_LEN] ^= 0x01;
    assert!(matches!(
        decode_raw_frame(&flipped_body, 128),
        Err(TcpNetError::ChecksumMismatch { .. })
    ));

    // JSON nesting depth ignores braces inside quoted/escaped strings and caps at MAX_JSON_NESTING_DEPTH.
    let mut at_limit = "[".repeat(MAX_JSON_NESTING_DEPTH);
    at_limit.push_str(r#""{{{\"}""#);
    at_limit.push_str(&"]".repeat(MAX_JSON_NESTING_DEPTH));
    assert!(validate_json_nesting_depth(at_limit.as_bytes(), MAX_JSON_NESTING_DEPTH).is_ok());

    let mut over_limit = "[".repeat(MAX_JSON_NESTING_DEPTH + 1);
    over_limit.push_str(&"]".repeat(MAX_JSON_NESTING_DEPTH + 1));
    assert!(matches!(
        validate_json_nesting_depth(over_limit.as_bytes(), MAX_JSON_NESTING_DEPTH),
        Err(TcpNetError::JsonNestingTooDeep { .. })
    ));
    let deep_frame = encode_raw_frame(
        0,
        CHANNEL_CONTROL,
        1,
        0,
        over_limit.as_bytes(),
        MAX_PAYLOAD_BYTES,
    )
    .expect("encode deep raw");
    assert!(matches!(
        decode_wire_frame(&deep_frame, MAX_PAYLOAD_BYTES),
        Err(TcpNetError::JsonNestingTooDeep { .. })
    ));

    // Display text rejects empty, oversized, control, zero-width, BiDi override, and BOM chars.
    assert!(validate_display_text("   ", "name", 16).is_err());
    assert!(validate_display_text("abcdefgh", "name", 4).is_err());
    assert!(validate_display_text("bad\0name", "name", 16).is_err());
    assert!(validate_display_text("zero\u{200B}width", "name", 16).is_err());
    assert!(validate_display_text("bidi\u{202E}spoof", "name", 16).is_err());
    assert!(validate_display_text("\u{FEFF}bom", "name", 16).is_err());
    assert_eq!(
        validate_display_text("  Stelle  ", "name", 16),
        Ok("Stelle")
    );

    // Pre-alloc header guard clamps caller ceiling to MAX_PAYLOAD_BYTES.
    let mut huge_hdr = [0u8; HEADER_LEN];
    huge_hdr[0..4].copy_from_slice(&FRAME_MAGIC);
    huge_hdr[4..6].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    huge_hdr[6] = 0;
    huge_hdr[7] = CHANNEL_SYNC;
    huge_hdr[24..28].copy_from_slice(&((MAX_PAYLOAD_BYTES as u32) + 1).to_le_bytes());
    assert_eq!(
        validate_frame_header_before_alloc(&huge_hdr, u32::MAX),
        Err(FrameGuardError::PayloadTooLarge {
            payload_len: (MAX_PAYLOAD_BYTES as u32) + 1,
            max_allowed: MAX_PAYLOAD_BYTES as u32,
        })
    );
}

#[test]
fn uniform_reconnect_token_rejection_and_header_seat_guard() {
    let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let mut server = LiveTcpPodServer::bind(bind_addr, QaMockHandler::default()).expect("bind");
    let addr = server.local_addr();

    let mut host = LiveTcpClient::connect_with_timeout(addr, IO_TIMEOUT).expect("connect host");
    host.send_join("Stelle", "astral_express").expect("join");
    let ClientNetEvent::Connected {
        seat,
        reconnect_token,
        ..
    } = wait_for_event(&mut host, |e| matches!(e, ClientNetEvent::Connected { .. }))
    else {
        panic!("expected Connected");
    };
    assert_eq!(seat, 0);
    host.send_start_match().expect("start match");
    let _ = wait_for_event(&mut host, |e| {
        matches!(e, ClientNetEvent::MatchStarted { .. })
    });
    host.disconnect();

    // Flip one ASCII character in a same-length wrong token.
    let mut wrong_token = reconnect_token.clone().into_bytes();
    wrong_token[0] = if wrong_token[0] == b'a' { b'b' } else { b'a' };
    let wrong_token = String::from_utf8(wrong_token).expect("utf8 token");

    let expected_uniform = "invalid seat or reconnect token";
    assert_eq!(
        send_raw_reconnect_expect_error(addr, seat, seat, String::new()),
        expected_uniform
    );
    assert_eq!(
        send_raw_reconnect_expect_error(addr, seat, seat, "x".repeat(200)),
        expected_uniform
    );
    assert_eq!(
        send_raw_reconnect_expect_error(addr, seat, seat, wrong_token),
        expected_uniform
    );
    assert_eq!(
        send_raw_reconnect_expect_error(addr, 3, 3, reconnect_token.clone()),
        expected_uniform
    );

    // Header seat mismatch fails closed.
    let mismatch_err = send_raw_reconnect_expect_error(addr, 1, seat, reconnect_token.clone());
    assert!(mismatch_err.contains("header seat"));

    // Valid token reconnect succeeds and returns isolated snapshot.
    let mut resumed =
        LiveTcpClient::connect_with_timeout(addr, IO_TIMEOUT).expect("connect resumed");
    resumed
        .send_reconnect(seat, reconnect_token)
        .expect("send reconnect");
    let ClientNetEvent::Reconnected {
        seat: resumed_seat,
        match_started,
        snapshot_json,
        ..
    } = wait_for_event(&mut resumed, |e| {
        matches!(e, ClientNetEvent::Reconnected { .. })
    })
    else {
        panic!("expected Reconnected");
    };
    assert_eq!(resumed_seat, seat);
    assert!(match_started);
    assert_eq!(
        snapshot_json.as_deref(),
        Some(r#"{"seat":0,"private":"hand-0"}"#)
    );

    resumed.disconnect();
    server.shutdown();
    assert!(!server.is_running());
}

#[test]
fn deterministic_wire_serialization_checksum_and_keepalive_invariants() {
    let messages = [
        WireMessage::Ping { nonce: 42 },
        WireMessage::Pong { nonce: 42 },
        WireMessage::Join {
            name: "Stelle".to_string(),
            deck_id: "astral_express".to_string(),
        },
        WireMessage::SetReady { ready: true },
        WireMessage::StartMatch,
        WireMessage::Command {
            payload_json: r#"{"kind":"pass"}"#.to_string(),
        },
        WireMessage::Leave,
        WireMessage::ServerShuttingDown,
    ];

    for (idx, msg) in messages.iter().enumerate() {
        let seq = (idx as u64) + 1;
        let bytes_a =
            encode_wire_frame(0, seq, idx as u64, msg, MAX_PAYLOAD_BYTES).expect("encode a");
        let bytes_b =
            encode_wire_frame(0, seq, idx as u64, msg, MAX_PAYLOAD_BYTES).expect("encode b");
        assert_eq!(bytes_a, bytes_b);
        assert_eq!(fnv1a_64(&bytes_a), fnv1a_64(&bytes_b));

        let decoded = decode_wire_frame(&bytes_a, MAX_PAYLOAD_BYTES).expect("decode");
        assert_eq!(decoded.message, *msg);
        assert_eq!(decoded.header.seq, seq);
        assert_eq!(decoded.header.ack, idx as u64);
        assert_eq!(decoded.header.prefix_bytes().len(), HEADER_PREFIX_LEN);
        assert_eq!(
            decoded.header.checksum,
            compute_frame_checksum(&decoded.header, &bytes_a[HEADER_LEN..])
        );
    }

    // ClientNetEvent JSON round-trip is strictly pure ASCII and deterministic.
    let event = ClientNetEvent::Snapshot {
        seq: 7,
        snapshot_json: r#"{"viewer":0}"#.to_string(),
    };
    let json_a = serde_json::to_string(&event).expect("serialize event a");
    let json_b = serde_json::to_string(&event).expect("serialize event b");
    assert!(json_a.is_ascii());
    assert_eq!(json_a, json_b);
    let roundtrip: ClientNetEvent = serde_json::from_str(&json_a).expect("deserialize event");
    assert_eq!(roundtrip, event);

    // KeepaliveConfig rejects invalid timeout orderings and over-3600s sessions.
    let base = KeepaliveConfig::default();
    for bad in [
        KeepaliveConfig {
            session_timeout_ms: CLOUD_RUN_MAX_SESSION_TIMEOUT_MS + 1,
            ..base
        },
        KeepaliveConfig {
            idle_timeout_ms: base.ping_interval_ms,
            ..base
        },
        KeepaliveConfig {
            proactive_reconnect_lead_ms: base.session_timeout_ms,
            ..base
        },
    ] {
        assert!(!bad.is_valid());
        assert_eq!(
            KeepaliveScheduler::try_new(bad, 0),
            Err(KeepaliveConfigError)
        );
    }

    // ResumeCursorGuard accepts exact forward window edge and rejects duplicate/stale/zero.
    let mut guard = ResumeCursorGuard::new();
    assert_eq!(guard.accept_seq(0), ResumeSeqDecision::RejectZero);
    assert_eq!(guard.accept_seq(1), ResumeSeqDecision::Accept);
    assert_eq!(
        guard.accept_seq(1 + RESUME_REPLAY_WINDOW_SIZE),
        ResumeSeqDecision::Accept
    );
    assert_eq!(
        guard.accept_seq(1),
        ResumeSeqDecision::RejectStale {
            highest: 1 + RESUME_REPLAY_WINDOW_SIZE,
            incoming: 1
        }
    );
    assert_eq!(
        guard.accept_seq(1 + RESUME_REPLAY_WINDOW_SIZE),
        ResumeSeqDecision::RejectDuplicate {
            incoming: 1 + RESUME_REPLAY_WINDOW_SIZE
        }
    );
}
