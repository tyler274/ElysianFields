#![forbid(unsafe_code)]
//! G146.30 offline live-binary loopback smoke E2E for `ef-ws-multiplayer-gateway`:
//! - Spawns the real compiled `ef-ws-multiplayer-gateway` binary on `127.0.0.1:<ephemeral>`
//! - Verifies HTTP `/healthz`, `/readyz`, `/api/downloads/manifest.json`, and static `/` headers
//! - Verifies HTTP rejects traversal and raw control characters (`400`/`403`)
//! - Connects 4 live RFC 6455 WebSocket clients verifying `Closed` decklist enforcement,
//!   forged/wrong-seat `ReconnectRoom` rejection, valid reconnect recovery, and clean shutdown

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
use ef_commander_live_session::DeckId;
use ef_format_ruleset_engine::FormatId;
use ef_ws_multiplayer_gateway::{
    MAX_WS_FRAME_BYTES, StaticResolveError, WS_CLOSE_NORMAL, WsFrame, WsOpcode,
    encode_close_payload, parse_http_request, resolve_static_file, try_pop_ws_frame,
    validate_download_base_url, write_ws_frame,
};

const TEST_TIMEOUT: Duration = Duration::from_secs(8);
const RFC_SAMPLE_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const CLIENT_MASK: [u8; 4] = [0x12, 0x34, 0x56, 0x78];

static TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);

struct ChildGuard {
    child: Child,
    web_root: PathBuf,
}

impl Drop for ChildGuard {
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

fn http_raw(addr: SocketAddr, req: &str) -> String {
    let mut stream = TcpStream::connect_timeout(&addr, TEST_TIMEOUT).expect("connect http");
    stream
        .set_read_timeout(Some(TEST_TIMEOUT))
        .expect("read timeout");
    stream
        .write_all(req.as_bytes())
        .expect("write http request");
    stream.flush().expect("flush http");
    let mut out = String::new();
    let _ = stream.read_to_string(&mut out);
    out
}

struct WsClient {
    stream: TcpStream,
    buf: Vec<u8>,
}

impl WsClient {
    fn connect(addr: SocketAddr) -> Self {
        let mut stream = TcpStream::connect_timeout(&addr, TEST_TIMEOUT).expect("connect ws");
        let _ = stream.set_nodelay(true);
        stream
            .set_read_timeout(Some(TEST_TIMEOUT))
            .expect("read timeout");
        stream
            .set_write_timeout(Some(TEST_TIMEOUT))
            .expect("write timeout");
        let req = format!(
            "GET /ws HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {RFC_SAMPLE_KEY}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).expect("send ws upgrade");
        stream.flush().expect("flush ws upgrade");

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
        let head = std::str::from_utf8(&buf[..head_end]).expect("utf8 handshake");
        assert!(head.starts_with("HTTP/1.1 101 Switching Protocols"));
        let _ = buf.drain(..head_end);
        Self { stream, buf }
    }

    fn send(&mut self, msg: &DedicatedClientMsg) {
        let json = serde_json::to_string(msg).expect("serialize client msg");
        write_ws_frame(
            &mut self.stream,
            WsOpcode::Text,
            json.as_bytes(),
            Some(CLIENT_MASK),
        )
        .expect("send ws frame");
    }

    fn recv_frame(&mut self) -> Option<WsFrame> {
        let deadline = Instant::now() + TEST_TIMEOUT;
        let mut tmp = [0u8; 4096];
        loop {
            if let Some(frame) =
                try_pop_ws_frame(&mut self.buf, false, MAX_WS_FRAME_BYTES).expect("decode frame")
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

#[test]
fn gateway_binary_smoke_health_static_ws_privacy_reconnect_and_shutdown() {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let web_root =
        std::env::temp_dir().join(format!("ef_g146_ws_bin_{}_{}", std::process::id(), seq));
    let _ = fs::remove_dir_all(&web_root);
    fs::create_dir_all(&web_root).expect("create web_root");
    fs::write(
        web_root.join("index.html"),
        "<!doctype html><title>Smoke</title>",
    )
    .expect("write index.html");

    let port = pick_ephemeral_port();
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let bin = env!("CARGO_BIN_EXE_ef-ws-multiplayer-gateway");

    let child = Command::new(bin)
        .env("EF_BIND_HOST", "127.0.0.1")
        .env("PORT", port.to_string())
        .env("EF_WEB_ROOT", &web_root)
        .env("EF_AI_BACKEND", "offline")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn ef-ws-multiplayer-gateway binary");

    let mut guard = ChildGuard { child, web_root };

    // Wait for /healthz readiness.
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
    assert!(health.is_ascii());
    assert!(health.contains("\"status\":\"ok\""));
    assert!(health.contains("Cross-Origin-Opener-Policy: same-origin"));
    assert!(health.contains("Cross-Origin-Embedder-Policy: require-corp"));
    assert!(health.contains("X-Content-Type-Options: nosniff"));

    let ready = http_raw(
        addr,
        "GET /readyz HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
    );
    assert!(ready.starts_with("HTTP/1.1 200 OK"));
    assert!(ready.contains("\"ready\":true"));

    let manifest = http_raw(
        addr,
        "GET /api/downloads/manifest.json HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
    );
    assert!(manifest.starts_with("HTTP/1.1 200 OK"));
    assert!(manifest.contains("\"schema_version\":\"1.0\""));

    let index = http_raw(
        addr,
        "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
    );
    assert!(index.starts_with("HTTP/1.1 200 OK"));
    assert!(index.contains("Smoke"));

    let trav = http_raw(
        addr,
        "GET /%2e%2e/etc/passwd HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
    );
    assert!(trav.starts_with("HTTP/1.1 403 Forbidden"));

    let ctrl = http_raw(
        addr,
        "GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Bad: a\x07b\r\nConnection: close\r\n\r\n",
    );
    assert!(ctrl.starts_with("HTTP/1.1 400 Bad Request"));

    // Connect 4 live RFC 6455 WS clients to the spawned binary.
    let mut seat0 = WsClient::connect(addr);
    seat0.send(&DedicatedClientMsg::CreateRoom(CreateRoomRequest {
        name: "G146 Bin Smoke Pod".to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: false,
        chess_clock_secs: 0,
        creator_name: "BinHost0".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(202630),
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
        let mut ws = WsClient::connect(addr);
        ws.send(&DedicatedClientMsg::JoinRoom {
            room_id: room_id.clone(),
            player_name: format!("BinSeat{expected_seat}"),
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

    // Closed decklists stay redacted across all 4 seats.
    for (viewer, cli) in clients.iter_mut().enumerate() {
        cli.send(&DedicatedClientMsg::RequestSeatDecklists);
        let entries = cli.wait_for("SeatDecklists", |msg| match msg {
            DedicatedServerMsg::SeatDecklists { entries, .. } => Some(entries),
            _ => None,
        });
        assert_decklists_redacted(viewer as u8, &entries);
    }

    // Ready up all 4 seats and launch the match so reconnect preserves seat reservation.
    for cli in &mut clients {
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
    for (seat, cli) in clients.iter_mut().enumerate() {
        let started = cli.wait_for("MatchStarted", |msg| match msg {
            DedicatedServerMsg::MatchStarted { seat: s, .. } if usize::from(s) == seat => {
                Some(true)
            }
            _ => None,
        });
        assert!(started);
    }

    // Forged and wrong-seat ReconnectRoom tokens fail closed.
    let mut forged = WsClient::connect(addr);
    forged.send(&DedicatedClientMsg::ReconnectRoom {
        room_id: room_id.clone(),
        seat: 1,
        token: "0000000000000000".to_owned(),
    });
    assert!(matches!(
        forged.recv_msg(),
        Some(DedicatedServerMsg::Error { .. })
    ));
    forged.close();

    let mut wrong_seat = WsClient::connect(addr);
    wrong_seat.send(&DedicatedClientMsg::ReconnectRoom {
        room_id: room_id.clone(),
        seat: 1,
        token: tokens[0].clone(),
    });
    assert!(matches!(
        wrong_seat.recv_msg(),
        Some(DedicatedServerMsg::Error { .. })
    ));
    wrong_seat.close();

    // Valid reconnect restores seat 1 cleanly.
    let old_seat1 = clients.remove(1);
    old_seat1.close();
    thread::sleep(Duration::from_millis(80));

    let mut rejoined = WsClient::connect(addr);
    rejoined.send(&DedicatedClientMsg::ReconnectRoom {
        room_id,
        seat: 1,
        token: tokens[1].clone(),
    });
    let rejoined_ok = rejoined.wait_for("ReconnectedRoom", |msg| match msg {
        DedicatedServerMsg::ReconnectedRoom { seat: 1, .. } => Some(true),
        _ => None,
    });
    assert!(rejoined_ok);
    rejoined.close();

    for cli in clients {
        cli.close();
    }

    // Explicitly terminate the binary and confirm clean exit + closed port.
    let _ = guard.child.kill();
    let _ = guard.child.wait();
    assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_err());
}

#[test]
fn http_parser_static_resolver_and_download_url_reject_controls_bidi_and_encoded_authority() {
    let mut bad_ctrl =
        b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Ctrl: ok\x00bad\r\n\r\n".to_vec();
    assert!(parse_http_request(&mut bad_ctrl, 4096).is_err());

    let mut bad_del =
        b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Del: ok\x7fbad\r\n\r\n".to_vec();
    assert!(parse_http_request(&mut bad_del, 4096).is_err());

    let dir = std::env::temp_dir().join(format!("ef_g146_static_{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    for bad_path in [
        "/a\u{202E}b.html",
        "/a\u{200B}.html",
        "/a%07b.html",
        "/%2e%2e/secret.html",
    ] {
        assert_eq!(
            resolve_static_file(&dir, bad_path),
            Err(StaticResolveError::Forbidden),
            "expected Forbidden for {bad_path:?}"
        );
    }
    let _ = fs::remove_dir_all(&dir);

    for bad_url in [
        "https://evil.invalid%40cdn.example/files",
        "https://cdn.example%3a443/files",
        "https://cdn.example/%252e/files",
    ] {
        assert!(
            validate_download_base_url(bad_url).is_err(),
            "expected Err for {bad_url}"
        );
    }
}
