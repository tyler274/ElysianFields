#![forbid(unsafe_code)]
//! Live-binary E2E covering AI proxy offline fallback/safety contracts,
//! `/api/downloads/manifest.json` integrity and security headers (`COOP`/`COEP`/`nosniff`/`CSP`),
//! spectator fog-of-war isolation under `Closed` decklists, Rule-0 override broadcasting and
//! admin gating, and clean binary shutdown + port release.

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
    CreateRoomRequest, DedicatedClientMsg, DedicatedServerMsg, RoomId, SpectatorTableSnapshot,
};
use ef_commander_live_session::{ClientCommand, DeckId, RedactedTableSnapshot, SessionPhase};
use ef_format_ruleset_engine::{FormatId, LobbyRulesetOverride};
use ef_ws_multiplayer_gateway::{
    AiBackendAvailability, AiBackendKind, AiProxyError, AiProxyRequest, COEP_HEADER, COOP_HEADER,
    GATEWAY_FALLBACK_NARRATOR_UUID, MAX_AI_PROMPT_BYTES, MAX_WS_FRAME_BYTES,
    PROXY_SPOILER_BOOK_5A_INDEX, PROXY_SPOILER_MARKER, SeatAiBudgetState, WS_CLOSE_NORMAL, WsFrame,
    WsOpcode, encode_close_payload, process_ai_proxy_exchange, try_pop_ws_frame, write_ws_frame,
};

const TEST_TIMEOUT: Duration = Duration::from_secs(8);
const RFC_SAMPLE_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";
const CLIENT_MASK: [u8; 4] = [0x63, 0x1A, 0x4E, 0x77];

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

fn http_get(addr: SocketAddr, path: &str, accept: Option<&str>) -> String {
    let mut stream = TcpStream::connect_timeout(&addr, TEST_TIMEOUT).expect("connect http");
    stream
        .set_read_timeout(Some(TEST_TIMEOUT))
        .expect("read timeout");
    let mut req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
    if let Some(a) = accept {
        req.push_str(&format!("Accept: {a}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).expect("write http get");
    stream.flush().expect("flush http get");
    let mut out = String::new();
    let _ = stream.read_to_string(&mut out);
    out
}

fn split_http_body(resp: &str) -> &str {
    resp.split_once("\r\n\r\n")
        .map(|(_, body)| body)
        .unwrap_or("")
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
        assert!(head.starts_with("HTTP/1.1 101 Switching Protocols"));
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

fn assert_spectator_has_no_hidden_ids(
    spec_snap: &SpectatorTableSnapshot,
    hands: &[BTreeSet<u64>; 4],
) {
    let serialized = serde_json::to_string(spec_snap).expect("serialize SpectatorTableSnapshot");
    assert!(!serialized.contains("viewer_hand"));
    assert!(!serialized.contains("legal_actions"));

    let mut public_ids = BTreeSet::new();
    for card in &spec_snap.exile_zone {
        public_ids.insert(card.card.object_id.0);
    }
    for seat_view in &spec_snap.seats {
        for card in seat_view
            .battlefield
            .iter()
            .chain(seat_view.graveyard.iter())
            .chain(seat_view.command_zone.iter())
        {
            public_ids.insert(card.card.object_id.0);
        }
    }
    for (seat, hand) in hands.iter().enumerate() {
        let leaked: BTreeSet<u64> = hand.intersection(&public_ids).copied().collect();
        assert!(
            leaked.is_empty(),
            "spectator public snapshot leaked seat {seat} hand ids: {leaked:?}"
        );
    }
}

#[test]
fn gateway_ai_proxy_offline_fallback_spoiler_and_control_char_gates() {
    let offline_avail = AiBackendAvailability {
        gemini_configured: false,
        local_gpu_configured: false,
        commercial_mode: true,
    };
    let budget = SeatAiBudgetState::default();

    // Deterministic offline fallback: pure ASCII, zero secrets, Commercial fallback narrator UUID.
    let ok_req = AiProxyRequest {
        seat_index: 0,
        requested_backend: AiBackendKind::GeminiApiFreeTier,
        spoiler_book_index: 0,
        prompt_text: "Describe the opening turn atmosphere.".to_owned(),
        estimated_tokens: 32,
        voice_uuid: "11111111-2222-3333-4444-555555555555".to_owned(),
        voice_non_commercial_only: true,
    };
    let dec = process_ai_proxy_exchange(&ok_req, "unused upstream reply", offline_avail, budget)
        .expect("offline fallback succeeds");
    assert_eq!(
        dec.resolved_backend,
        AiBackendKind::OfflineDeterministicFallback
    );
    assert!(dec.sanitized_reply.is_ascii());
    assert!(!dec.sanitized_reply.is_empty());
    assert!(dec.voice_fallback_used);
    assert_eq!(dec.active_voice_uuid, GATEWAY_FALLBACK_NARRATOR_UUID);

    // Book 1-4B spoiler scrubbing catches obfuscated late-arc alias.
    let gated_alias = concat!("Ni", "\u{200B}", "h!", "lux");
    let spoiler_req = AiProxyRequest {
        prompt_text: format!("Tell me about {gated_alias}"),
        spoiler_book_index: PROXY_SPOILER_BOOK_5A_INDEX - 1,
        ..ok_req.clone()
    };
    let scrubbed = process_ai_proxy_exchange(&spoiler_req, "ignored", offline_avail, budget)
        .expect("spoiler scrubbed cleanly");
    assert!(scrubbed.prompt_spoiler_scrubbed);
    assert!(scrubbed.sanitized_prompt.contains(PROXY_SPOILER_MARKER));

    // Oversized prompt fails closed.
    let huge_req = AiProxyRequest {
        prompt_text: "a".repeat(MAX_AI_PROMPT_BYTES + 1),
        ..ok_req.clone()
    };
    assert!(matches!(
        process_ai_proxy_exchange(&huge_req, "ignored", offline_avail, budget),
        Err(AiProxyError::InvalidPromptSize { .. })
    ));

    // Empty prompt fails closed.
    let empty_req = AiProxyRequest {
        prompt_text: String::new(),
        ..ok_req.clone()
    };
    assert!(matches!(
        process_ai_proxy_exchange(&empty_req, "ignored", offline_avail, budget),
        Err(AiProxyError::InvalidPromptSize { bytes: 0, .. })
    ));

    // Control characters (C0/DEL/C1) inside prompt fail closed.
    for bad in [
        "hello\x00world",
        "hello\x07world",
        "hello\x1b[31m",
        "hello\x7f",
        "hello\u{0085}line",
    ] {
        let ctrl_req = AiProxyRequest {
            prompt_text: bad.to_owned(),
            ..ok_req.clone()
        };
        assert_eq!(
            process_ai_proxy_exchange(&ctrl_req, "ignored", offline_avail, budget),
            Err(AiProxyError::ControlCharInPrompt),
            "expected ControlCharInPrompt for {bad:?}"
        );
    }
}

#[test]
fn gateway_live_binary_downloads_spectator_isolation_rule0_and_shutdown() {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let web_root =
        std::env::temp_dir().join(format!("ef_g146_ai_dl_sp_{}_{}", std::process::id(), seq));
    let _ = fs::remove_dir_all(&web_root);
    fs::create_dir_all(&web_root).expect("create temp EF_WEB_ROOT");
    fs::write(
        web_root.join("index.html"),
        "<!doctype html><title>DownloadsAndSpectator</title>",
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

    // Wait for readiness.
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

    // Verify /api/downloads/manifest.json security headers + artifact integrity across all 6 platforms.
    let manifest_resp = http_get(addr, "/api/downloads/manifest.json", None);
    assert!(manifest_resp.starts_with("HTTP/1.1 200 OK"));
    assert!(manifest_resp.contains(&format!("Cross-Origin-Opener-Policy: {COOP_HEADER}")));
    assert!(manifest_resp.contains(&format!("Cross-Origin-Embedder-Policy: {COEP_HEADER}")));
    assert!(manifest_resp.contains("X-Content-Type-Options: nosniff"));
    assert!(manifest_resp.contains("Content-Security-Policy:"));
    assert!(manifest_resp.is_ascii());

    let manifest_json: serde_json::Value =
        serde_json::from_str(split_http_body(&manifest_resp)).expect("parse manifest json");
    assert_eq!(manifest_json["schema_version"], "1.0");
    let artifacts = manifest_json["artifacts"]
        .as_array()
        .expect("artifacts array");
    let platforms: BTreeSet<&str> = artifacts
        .iter()
        .filter_map(|a| a["platform"].as_str())
        .collect();
    for expected in [
        "wasm-web",
        "windows-x86_64",
        "macos-arm64",
        "macos-x86_64",
        "linux-x86_64",
        "android-apk",
    ] {
        assert!(platforms.contains(expected), "missing platform {expected}");
    }

    let dl_html = http_get(addr, "/downloads", None);
    assert!(dl_html.starts_with("HTTP/1.1 200 OK"));
    assert!(dl_html.contains("/api/downloads/manifest.json"));
    assert!(dl_html.contains("Content-Security-Policy:"));

    // Create 4p Commander pod allowing spectators with Closed decklists.
    let mut seat0 = WsClient::connect(addr, None);
    seat0.send(&DedicatedClientMsg::CreateRoom(CreateRoomRequest {
        name: "G146 Rule0 Spectator Pod".to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 0,
        creator_name: "Rule0Host".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(202674),
    }));
    let room_id: RoomId = seat0.wait_for("RoomCreated", |msg| match msg {
        DedicatedServerMsg::RoomCreated {
            room_id, seat: 0, ..
        } => Some(room_id),
        _ => None,
    });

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
            player_name: format!("Player{expected_seat}"),
            password: None,
            deck_id,
            submitted_deck: None,
        });
        let joined_ok = ws.wait_for("JoinedRoom", |msg| match msg {
            DedicatedServerMsg::JoinedRoom { seat, .. } if seat == expected_seat => Some(true),
            _ => None,
        });
        assert!(joined_ok);
        clients.push(ws);
    }

    // Rule-0 override: non-admin rejected; host broadcasts Rule0Updated with diff summary.
    let mut override_cfg = LobbyRulesetOverride::none();
    override_cfg
        .house_banned_cards
        .insert("Sol Ring".to_owned());
    override_cfg.unbanned_cards.insert("Mana Crypt".to_owned());

    clients[1].send(&DedicatedClientMsg::UpdateRule0Override {
        override_cfg: override_cfg.clone(),
    });
    let denied = clients[1].wait_for("AdminActionRejected", |msg| match msg {
        DedicatedServerMsg::AdminActionRejected { reason } => Some(reason),
        _ => None,
    });
    assert!(!denied.is_empty());

    clients[0].send(&DedicatedClientMsg::UpdateRule0Override { override_cfg });
    let (rule0_hash, diff_count) = clients[0].wait_for("Rule0Updated", |msg| match msg {
        DedicatedServerMsg::Rule0Updated {
            room_id: r,
            effective_ruleset_hash,
            rule0_diffs,
            ..
        } if r == room_id => Some((effective_ruleset_hash, rule0_diffs.len())),
        _ => None,
    });
    assert_ne!(rule0_hash, 0);
    assert!(diff_count >= 1);

    // Connect live spectator client before match start.
    let mut spectator = WsClient::connect(addr, Some(&allowed_origin));
    spectator.send(&DedicatedClientMsg::SpectateRoom {
        room_id: room_id.clone(),
        spectator_name: "ObserverOne".to_owned(),
    });
    let spec_joined = spectator.wait_for("SpectatingRoom", |msg| match msg {
        DedicatedServerMsg::SpectatingRoom { room_id: r, .. } if r == room_id => Some(true),
        _ => None,
    });
    assert!(spec_joined);

    // Spectator requesting seat decklists under Closed visibility sees zero opponent decklists.
    spectator.send(&DedicatedClientMsg::RequestSeatDecklists);
    let spec_dl_ok = spectator.wait_for("spectator SeatDecklists/Error", |msg| match msg {
        DedicatedServerMsg::SeatDecklists { entries, .. } => {
            assert!(entries.iter().all(|e| e.decklist_redacted
                && e.custom_deck_name.is_none()
                && e.visible_decklist.is_none()));
            Some(true)
        }
        DedicatedServerMsg::Error { .. } => Some(true),
        _ => None,
    });
    assert!(spec_dl_ok);

    // Ready up and start match; confirm spectator snapshot leaks zero hidden hand IDs.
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
    let mut snaps = Vec::with_capacity(4);
    for (seat, cli) in clients.iter_mut().enumerate() {
        let snap = cli.wait_for("MatchStarted", |msg| match msg {
            DedicatedServerMsg::MatchStarted {
                seat: s, snapshot, ..
            } if usize::from(s) == seat => Some(snapshot),
            _ => None,
        });
        snaps.push(snap);
    }
    let mut latest: [RedactedTableSnapshot; 4] = snaps.try_into().expect("four snapshots");
    let mut spec_snap = spectator.wait_for("SpectatorMatchStarted", |msg| match msg {
        DedicatedServerMsg::SpectatorMatchStarted { snapshot, .. } => Some(snapshot),
        DedicatedServerMsg::SpectatorSnapshot { snapshot, .. } => Some(snapshot),
        _ => None,
    });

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
        spec_snap = spectator.wait_for("ActiveGame SpectatorSnapshot", |msg| match msg {
            DedicatedServerMsg::SpectatorSnapshot { snapshot, .. }
                if snapshot.session_phase == SessionPhase::ActiveGame =>
            {
                Some(snapshot)
            }
            _ => None,
        });
    }

    let hands: [BTreeSet<u64>; 4] = [
        hand_ids(&latest[0]),
        hand_ids(&latest[1]),
        hand_ids(&latest[2]),
        hand_ids(&latest[3]),
    ];
    assert_spectator_has_no_hidden_ids(&spec_snap, &hands);

    spectator.close();
    for cli in clients {
        cli.close();
    }

    guard.shutdown();
    assert!(
        TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_err(),
        "gateway listening socket should be closed after shutdown"
    );
}
