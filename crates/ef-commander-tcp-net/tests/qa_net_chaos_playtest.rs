//! Autonomous multiplayer TCP chaos, security, reconnect, and fuzzing QA suite.
//!
//! Spawns the real `ef-game-app --serve-pod 127.0.0.1:<port>` binary when
//! `EF_GAME_APP_BIN` points to an existing executable (otherwise skips cleanly),
//! and attacks the live `EFNT` TCP server over real loopback sockets.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use ef_commander_tcp_net::{
    CHANNEL_CONTROL, CHANNEL_SYNC, ClientNetEvent, FRAME_MAGIC, FrameHeader, HEADER_LEN,
    LiveTcpClient, MAX_PAYLOAD_BYTES, PROTOCOL_VERSION, SERVER_SEAT_ID, WireFrame, WireMessage,
    compute_frame_checksum, encode_raw_frame, encode_wire_frame, try_pop_frame,
};

const TIMEOUT: Duration = Duration::from_secs(5);
const SHORT_TIMEOUT: Duration = Duration::from_secs(2);
const DECK_IDS: [&str; 4] = [
    "astral_express",
    "belobog_citadel",
    "xianzhou_luofu",
    "penacony_reverie",
];

fn resolve_game_app_bin() -> Option<PathBuf> {
    let raw = std::env::var_os("EF_GAME_APP_BIN")?;
    let path = PathBuf::from(raw);
    if path.is_file() {
        Some(path)
    } else {
        eprintln!(
            "skipping: EF_GAME_APP_BIN does not exist at {}",
            path.display()
        );
        None
    }
}

fn free_loopback_addr() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral loopback port");
    listener.local_addr().expect("read ephemeral local_addr")
}

struct SpawnedPod {
    child: Child,
    addr: SocketAddr,
    stdout_log: Arc<Mutex<Vec<String>>>,
    stderr_log: Arc<Mutex<Vec<String>>>,
    bind_race_on_ready_line: bool,
    _stdout_thread: Option<thread::JoinHandle<()>>,
    _stderr_thread: Option<thread::JoinHandle<()>>,
}

impl SpawnedPod {
    fn spawn(bin: &PathBuf, seats: u8, bots: u8) -> Self {
        let addr = free_loopback_addr();
        let mut child = Command::new(bin)
            .args([
                "--serve-pod",
                &addr.to_string(),
                "--seats",
                &seats.to_string(),
                "--bots",
                &bots.to_string(),
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn ef-game-app --serve-pod");

        let stdout = child.stdout.take().expect("capture stdout");
        let stderr = child.stderr.take().expect("capture stderr");

        let stdout_log = Arc::new(Mutex::new(Vec::new()));
        let stderr_log = Arc::new(Mutex::new(Vec::new()));
        let (ready_tx, ready_rx) = mpsc::channel();

        let stdout_log_bg = Arc::clone(&stdout_log);
        let stdout_thread = thread::spawn(move || {
            let reader = BufReader::new(stdout);
            let mut sent_ready = false;
            for line in reader.lines().map_while(Result::ok) {
                if !sent_ready && line.contains("serving EFNT Commander pod") {
                    sent_ready = true;
                    let _ = ready_tx.send(line.clone());
                }
                if let Ok(mut guard) = stdout_log_bg.lock() {
                    guard.push(line);
                }
            }
        });

        let stderr_log_bg = Arc::clone(&stderr_log);
        let stderr_thread = thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines().map_while(Result::ok) {
                if let Ok(mut guard) = stderr_log_bg.lock() {
                    guard.push(line);
                }
            }
        });

        let ready_line = ready_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("timed out waiting for ef-game-app ready line");
        assert!(
            ready_line.contains(&addr.to_string()),
            "ready line did not mention bound addr {addr}: {ready_line}"
        );

        // Immediately probe whether the TCP port is actually accepting when the ready line prints.
        let immediate_connect =
            TcpStream::connect_timeout(&addr, Duration::from_millis(50)).is_ok();
        let bind_race_on_ready_line = !immediate_connect;

        // Wait until the listener is actually bound before starting the test body.
        let deadline = Instant::now() + TIMEOUT;
        let mut ready = immediate_connect;
        while !ready && Instant::now() < deadline {
            if let Ok(stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(100)) {
                drop(stream);
                ready = true;
                break;
            }
            if let Ok(Some(status)) = child.try_wait() {
                panic!(
                    "ef-game-app exited prematurely ({status}); stderr: {:?}",
                    stderr_log
                );
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            ready,
            "ef-game-app printed ready line but TCP port {addr} never became reachable; stderr: {:?}",
            stderr_log
        );

        Self {
            child,
            addr,
            stdout_log,
            stderr_log,
            bind_race_on_ready_line,
            _stdout_thread: Some(stdout_thread),
            _stderr_thread: Some(stderr_thread),
        }
    }

    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn pid(&self) -> u32 {
        self.child.id()
    }

    fn stderr_snapshot(&self) -> Vec<String> {
        self.stderr_log
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn assert_no_panic_in_stderr(&self) {
        let lines = self.stderr_snapshot();
        for line in &lines {
            assert!(
                !line.contains("panicked at"),
                "server process panicked! stderr: {lines:?}"
            );
        }
    }

    fn shutdown_and_assert_no_orphan(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(h) = self._stdout_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self._stderr_thread.take() {
            let _ = h.join();
        }
        let port_closed =
            TcpStream::connect_timeout(&self.addr, Duration::from_millis(150)).is_err();
        assert!(
            port_closed,
            "expected TCP port {} to close after killing pod server (stdout: {:?}, stderr: {:?})",
            self.addr, self.stdout_log, self.stderr_log
        );
    }
}

impl Drop for SpawnedPod {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn wait_for_event(
    client: &mut LiveTcpClient,
    timeout: Duration,
    mut pred: impl FnMut(&ClientNetEvent) -> bool,
) -> ClientNetEvent {
    let deadline = Instant::now() + timeout;
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        if let Some(ev) = client.poll_event() {
            if pred(&ev) {
                return ev;
            }
            seen.push(ev);
        } else {
            thread::sleep(Duration::from_millis(2));
        }
    }
    panic!("timed out waiting for expected ClientNetEvent; seen events: {seen:?}");
}

fn try_wait_for_event(
    client: &mut LiveTcpClient,
    timeout: Duration,
    mut pred: impl FnMut(&ClientNetEvent) -> bool,
) -> Option<ClientNetEvent> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(ev) = client.poll_event() {
            if pred(&ev) {
                return Some(ev);
            }
        } else {
            thread::sleep(Duration::from_millis(2));
        }
    }
    None
}

fn connect_and_join_four(addr: SocketAddr) -> (Vec<LiveTcpClient>, Vec<String>) {
    let mut clients = Vec::with_capacity(4);
    let mut tokens = vec![String::new(); 4];
    for idx in 0..4 {
        let mut client = LiveTcpClient::connect_with_timeout(addr, TIMEOUT)
            .expect("connect LiveTcpClient to pod");
        client
            .send_join(format!("Player{idx}"), DECK_IDS[idx])
            .expect("send Join");
        let ev = wait_for_event(&mut client, TIMEOUT, |e| {
            matches!(e, ClientNetEvent::Connected { .. })
        });
        let ClientNetEvent::Connected {
            seat,
            reconnect_token,
            ..
        } = ev
        else {
            unreachable!()
        };
        assert_eq!(seat as usize, idx, "expected sequential seat assignment");
        assert!(
            !reconnect_token.is_empty(),
            "reconnect token must be non-empty"
        );
        tokens[idx] = reconnect_token;
        clients.push(client);
    }
    let unique: HashSet<&String> = tokens.iter().collect();
    assert_eq!(unique.len(), 4, "all 4 reconnect tokens must be distinct");
    (clients, tokens)
}

fn ready_and_start_four(clients: &mut [LiveTcpClient]) -> Vec<usize> {
    for client in clients.iter_mut() {
        client.send_set_ready(true).expect("send SetReady");
    }
    // Wait until host sees all 4 seats ready before starting.
    wait_for_event(&mut clients[0], TIMEOUT, |ev| {
        matches!(
            ev,
            ClientNetEvent::LobbyUpdated(lobby)
                if lobby.seats.len() == 4 && lobby.seats.iter().all(|s| s.ready)
        )
    });
    clients[0].send_start_match().expect("host send StartMatch");

    let mut snap_lens = Vec::with_capacity(4);
    for (idx, client) in clients.iter_mut().enumerate() {
        let ev = wait_for_event(client, TIMEOUT, |e| {
            matches!(e, ClientNetEvent::MatchStarted { .. })
        });
        let ClientNetEvent::MatchStarted { snapshot_json } = ev else {
            unreachable!()
        };
        let parsed: serde_json::Value =
            serde_json::from_str(&snapshot_json).expect("MatchStarted snapshot must be valid JSON");
        assert!(
            parsed.is_object(),
            "seat {idx} MatchStarted snapshot should be JSON object"
        );
        snap_lens.push(snapshot_json.len());
    }
    snap_lens
}

fn keep_all_hands(clients: &mut [LiveTcpClient]) {
    let keep_json = r#"{"keep_hand":{"bottom_card_ids":[]}}"#;
    for client in clients.iter_mut() {
        client.send_command_json(keep_json).expect("send KeepHand");
    }
    for client in clients.iter_mut() {
        wait_for_event(client, TIMEOUT, |e| {
            matches!(e, ClientNetEvent::Snapshot { .. })
        });
    }
}

fn raw_connect(addr: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect_timeout(&addr, TIMEOUT).expect("raw TCP connect");
    stream
        .set_read_timeout(Some(SHORT_TIMEOUT))
        .expect("set_read_timeout");
    stream
        .set_write_timeout(Some(SHORT_TIMEOUT))
        .expect("set_write_timeout");
    stream.set_nodelay(true).expect("set_nodelay");
    stream
}

fn read_raw_frame(stream: &mut TcpStream) -> Result<Option<WireFrame>, String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let deadline = Instant::now() + SHORT_TIMEOUT;
    while Instant::now() < deadline {
        match try_pop_frame(&mut buf, MAX_PAYLOAD_BYTES) {
            Ok(Some(frame)) => return Ok(Some(frame)),
            Ok(None) => {}
            Err(err) => return Err(format!("decode error: {err}")),
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Ok(None),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(err)
                if err.kind() == ErrorKind::WouldBlock || err.kind() == ErrorKind::TimedOut =>
            {
                return Err("timed out reading frame".to_string());
            }
            Err(err) => return Err(format!("read error: {err}")),
        }
    }
    Err("deadline exceeded reading frame".to_string())
}

fn assert_raw_rejected_and_closed(mut stream: TcpStream, label: &str) {
    let mut got_error = false;
    let mut saw_eof_or_reset = false;
    let deadline = Instant::now() + SHORT_TIMEOUT;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while Instant::now() < deadline {
        match stream.read(&mut chunk) {
            Ok(0) => {
                saw_eof_or_reset = true;
                break;
            }
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                while let Ok(Some(frame)) = try_pop_frame(&mut buf, MAX_PAYLOAD_BYTES) {
                    if matches!(frame.message, WireMessage::Error { .. }) {
                        got_error = true;
                    }
                }
            }
            Err(err)
                if err.kind() == ErrorKind::ConnectionReset
                    || err.kind() == ErrorKind::BrokenPipe
                    || err.kind() == ErrorKind::UnexpectedEof =>
            {
                saw_eof_or_reset = true;
                break;
            }
            Err(err)
                if err.kind() == ErrorKind::WouldBlock || err.kind() == ErrorKind::TimedOut =>
            {
                break;
            }
            Err(_) => {
                saw_eof_or_reset = true;
                break;
            }
        }
    }
    assert!(
        got_error || saw_eof_or_reset,
        "{label}: expected server Error frame or closed connection, got neither"
    );
}

fn make_raw_header_bytes(
    version: u16,
    seat_id: u8,
    channel_id: u8,
    seq: u64,
    payload: &[u8],
    declared_len_override: Option<u32>,
) -> Vec<u8> {
    let payload_len = declared_len_override.unwrap_or(payload.len() as u32);
    let mut header = FrameHeader {
        protocol_version: version,
        seat_id,
        channel_id,
        seq,
        ack: 0,
        payload_len,
        checksum: 0,
    };
    header.checksum = compute_frame_checksum(&header, payload);
    let mut bytes = Vec::with_capacity(HEADER_LEN + payload.len());
    bytes.extend_from_slice(&header.to_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

fn verify_ping_pong(client: &mut LiveTcpClient, nonce: u64, label: &str) {
    client
        .send_ping(nonce)
        .unwrap_or_else(|err| panic!("{label}: send_ping failed: {err}"));
    wait_for_event(
        client,
        TIMEOUT,
        |ev| matches!(ev, ClientNetEvent::Pong { nonce: got } if *got == nonce),
    );
}

#[test]
fn real_binary_four_seat_handshake_play_and_clean_shutdown() {
    let Some(bin) = resolve_game_app_bin() else {
        return;
    };
    let mut pod = SpawnedPod::spawn(&bin, 4, 0);
    if pod.bind_race_on_ready_line {
        eprintln!(
            "FINDING [readiness-race]: ef-game-app printed ready line before TCP listener finished binding"
        );
    }

    let (mut clients, _tokens) = connect_and_join_four(pod.addr);

    // Non-host start request must be rejected cleanly without disconnecting seat 1.
    clients[1].send_start_match().expect("non-host StartMatch");
    wait_for_event(&mut clients[1], TIMEOUT, |ev| {
        matches!(ev, ClientNetEvent::CommandRejected { .. })
    });
    assert!(clients[1].is_connected());

    let snap_lens = ready_and_start_four(&mut clients);
    eprintln!(
        "INFO: MatchStarted snapshot sizes (bytes): {snap_lens:?} (limit={MAX_PAYLOAD_BYTES})"
    );
    for (seat, &len) in snap_lens.iter().enumerate() {
        assert!(
            len < MAX_PAYLOAD_BYTES,
            "seat {seat} snapshot exceeded MAX_PAYLOAD_BYTES: {len}"
        );
    }

    keep_all_hands(&mut clients);

    // Verify invalid gameplay command JSON returns CommandRejected without kicking seat 0.
    clients[0]
        .send_command_json(r#"{"not_a_real_command":true}"#)
        .expect("send invalid command");
    wait_for_event(&mut clients[0], TIMEOUT, |ev| {
        matches!(ev, ClientNetEvent::CommandRejected { .. })
    });

    // Verify valid chat emote and keepalive across all 4 seats.
    clients[0]
        .send_command_json(r#"{"chat_emote":{"emote_id":"gg","message":"glhf"}}"#)
        .expect("send ChatEmote");
    for (seat, client) in clients.iter_mut().enumerate() {
        wait_for_event(client, TIMEOUT, |ev| {
            matches!(ev, ClientNetEvent::Snapshot { .. })
        });
        verify_ping_pong(client, 1000 + seat as u64, &format!("seat {seat}"));
    }

    // Attempt a real priority pass from seat 0 (may succeed or reject depending on APNAP turn order).
    clients[0]
        .send_command_json(r#""pass_priority""#)
        .expect("send PassPriority");
    wait_for_event(&mut clients[0], TIMEOUT, |ev| {
        matches!(
            ev,
            ClientNetEvent::Snapshot { .. } | ClientNetEvent::CommandRejected { .. }
        )
    });

    assert!(pod.is_alive(), "server must remain alive after 4-seat play");
    pod.assert_no_panic_in_stderr();
    drop(clients);
    pod.shutdown_and_assert_no_orphan();
}

#[test]
fn real_binary_mid_combat_drop_and_valid_reconnect() {
    let Some(bin) = resolve_game_app_bin() else {
        return;
    };
    let mut pod = SpawnedPod::spawn(&bin, 4, 0);

    // Use raw socket for Seat 2 so we can abruptly drop TCP without sending WireMessage::Leave.
    let mut seat0 = LiveTcpClient::connect_with_timeout(pod.addr, TIMEOUT).expect("seat 0 connect");
    seat0
        .send_join("Player0", DECK_IDS[0])
        .expect("seat 0 join");
    let ClientNetEvent::Connected { seat: s0, .. } = wait_for_event(&mut seat0, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Connected { .. })
    }) else {
        unreachable!()
    };
    assert_eq!(s0, 0);

    let mut seat1 = LiveTcpClient::connect_with_timeout(pod.addr, TIMEOUT).expect("seat 1 connect");
    seat1
        .send_join("Player1", DECK_IDS[1])
        .expect("seat 1 join");
    let ClientNetEvent::Connected { seat: s1, .. } = wait_for_event(&mut seat1, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Connected { .. })
    }) else {
        unreachable!()
    };
    assert_eq!(s1, 1);

    let mut raw_seat2 = raw_connect(pod.addr);
    let join2 = encode_wire_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &WireMessage::Join {
            name: "Player2".to_string(),
            deck_id: DECK_IDS[2].to_string(),
        },
        MAX_PAYLOAD_BYTES,
    )
    .expect("encode join2");
    raw_seat2.write_all(&join2).expect("write join2");
    let welcome2 = read_raw_frame(&mut raw_seat2)
        .expect("read welcome2")
        .expect("welcome2 frame");
    let WireMessage::Welcome {
        seat: s2,
        reconnect_token: token2,
        ..
    } = welcome2.message
    else {
        panic!("expected Welcome for seat 2, got {:?}", welcome2.message);
    };
    assert_eq!(s2, 2);

    let mut seat3 = LiveTcpClient::connect_with_timeout(pod.addr, TIMEOUT).expect("seat 3 connect");
    seat3
        .send_join("Player3", DECK_IDS[3])
        .expect("seat 3 join");
    let ClientNetEvent::Connected { seat: s3, .. } = wait_for_event(&mut seat3, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Connected { .. })
    }) else {
        unreachable!()
    };
    assert_eq!(s3, 3);

    // Ready all 4 and start match.
    seat0.send_set_ready(true).expect("ready 0");
    seat1.send_set_ready(true).expect("ready 1");
    let ready2 = encode_wire_frame(
        2,
        2,
        welcome2.header.seq,
        &WireMessage::SetReady { ready: true },
        MAX_PAYLOAD_BYTES,
    )
    .expect("encode ready2");
    raw_seat2.write_all(&ready2).expect("write ready2");
    seat3.send_set_ready(true).expect("ready 3");

    wait_for_event(&mut seat0, TIMEOUT, |ev| {
        matches!(
            ev,
            ClientNetEvent::LobbyUpdated(lobby)
                if lobby.seats.len() == 4 && lobby.seats.iter().all(|s| s.ready)
        )
    });
    seat0.send_start_match().expect("start match");

    for c in [&mut seat0, &mut seat1, &mut seat3] {
        wait_for_event(c, TIMEOUT, |e| {
            matches!(e, ClientNetEvent::MatchStarted { .. })
        });
    }
    let keep_json = r#"{"keep_hand":{"bottom_card_ids":[]}}"#;
    for c in [&mut seat0, &mut seat1, &mut seat3] {
        c.send_command_json(keep_json).expect("keep hand");
    }
    let keep2 = encode_wire_frame(
        2,
        3,
        welcome2.header.seq,
        &WireMessage::Command {
            payload_json: keep_json.to_string(),
        },
        MAX_PAYLOAD_BYTES,
    )
    .expect("encode keep2");
    raw_seat2.write_all(&keep2).expect("write keep2");

    // Abruptly drop Seat 2 TCP socket with no Leave frame!
    let _ = raw_seat2.shutdown(std::net::Shutdown::Both);
    drop(raw_seat2);

    // Remaining 3 seats must stay connected and receive PeerDisconnected { seat: 2 }.
    for (idx, c) in [(0, &mut seat0), (1, &mut seat1), (3, &mut seat3)] {
        wait_for_event(c, TIMEOUT, |e| {
            matches!(e, ClientNetEvent::PeerDisconnected { seat: 2 })
        });
        assert!(
            c.is_connected(),
            "seat {idx} must stay connected after seat 2 drop"
        );
    }

    // Advance match state while Seat 2 is offline.
    seat0
        .send_command_json(r#"{"chat_emote":{"emote_id":"brb","message":"seat2 dropped"}}"#)
        .expect("emote while seat2 offline");
    for c in [&mut seat0, &mut seat1, &mut seat3] {
        wait_for_event(c, TIMEOUT, |e| matches!(e, ClientNetEvent::Snapshot { .. }));
    }

    // Reconnect Seat 2 with valid token and verify catch-up snapshot arrives.
    let mut seat2_reconn =
        LiveTcpClient::connect_with_timeout(pod.addr, TIMEOUT).expect("seat 2 reconnect tcp");
    seat2_reconn
        .send_reconnect(2, &token2)
        .expect("send valid reconnect");
    let reconn_ev = wait_for_event(&mut seat2_reconn, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Reconnected { .. })
    });
    let ClientNetEvent::Reconnected {
        seat,
        match_started,
        snapshot_json,
        ..
    } = reconn_ev
    else {
        unreachable!()
    };
    assert_eq!(seat, 2);
    assert!(match_started, "reconnected seat must know match is started");
    let snap = snapshot_json.expect("reconnected seat must receive catch-up snapshot");
    assert!(
        snap.contains("seat2 dropped") || serde_json::from_str::<serde_json::Value>(&snap).is_ok(),
        "catch-up snapshot must be valid JSON"
    );

    // Peers must receive PeerReconnected { seat: 2 }.
    for c in [&mut seat0, &mut seat1, &mut seat3] {
        wait_for_event(c, TIMEOUT, |e| {
            matches!(e, ClientNetEvent::PeerReconnected { seat: 2 })
        });
    }

    // Reconnected Seat 2 must be able to keep playing!
    seat2_reconn
        .send_command_json(r#"{"chat_emote":{"emote_id":"back","message":"seat2 reconnected"}}"#)
        .expect("seat 2 post-reconnect emote");
    wait_for_event(&mut seat0, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Snapshot { .. })
    });
    verify_ping_pong(&mut seat2_reconn, 2002, "reconnected seat 2");

    // Stale-socket eviction: reconnecting again with valid token while seat2_reconn is active
    // must evict old socket WITHOUT firing a bogus PeerDisconnected { seat: 2 }.
    let mut seat2_takeover =
        LiveTcpClient::connect_with_timeout(pod.addr, TIMEOUT).expect("seat 2 takeover connect");
    seat2_takeover
        .send_reconnect(2, &token2)
        .expect("send takeover reconnect");
    wait_for_event(&mut seat2_takeover, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Reconnected { seat: 2, .. })
    });
    verify_ping_pong(&mut seat2_takeover, 2022, "takeover seat 2");
    assert!(
        try_wait_for_event(&mut seat0, Duration::from_millis(200), |e| {
            matches!(e, ClientNetEvent::PeerDisconnected { seat: 2 })
        })
        .is_none(),
        "valid reconnect takeover must not emit bogus PeerDisconnected"
    );

    assert!(pod.is_alive());
    pod.assert_no_panic_in_stderr();
    pod.shutdown_and_assert_no_orphan();
}

#[test]
fn real_binary_token_hijack_spoofing_and_full_pod_rejection() {
    let Some(bin) = resolve_game_app_bin() else {
        return;
    };
    let mut pod = SpawnedPod::spawn(&bin, 4, 0);
    let (mut clients, tokens) = connect_and_join_four(pod.addr);

    // Attack 1: 5th client joining full 4-seat pod BEFORE match start.
    {
        let mut fifth = raw_connect(pod.addr);
        let frame = encode_wire_frame(
            SERVER_SEAT_ID,
            1,
            0,
            &WireMessage::Join {
                name: "IntruderPreStart".to_string(),
                deck_id: DECK_IDS[0].to_string(),
            },
            MAX_PAYLOAD_BYTES,
        )
        .expect("encode 5th join");
        fifth.write_all(&frame).expect("write 5th join");
        assert_raw_rejected_and_closed(fifth, "5th join before start");
    }

    ready_and_start_four(&mut clients);
    keep_all_hands(&mut clients);

    // Attack 2: 5th client joining full 4-seat pod AFTER match start.
    {
        let mut fifth = raw_connect(pod.addr);
        let frame = encode_wire_frame(
            SERVER_SEAT_ID,
            1,
            0,
            &WireMessage::Join {
                name: "IntruderPostStart".to_string(),
                deck_id: DECK_IDS[0].to_string(),
            },
            MAX_PAYLOAD_BYTES,
        )
        .expect("encode 5th join post-start");
        fifth.write_all(&frame).expect("write 5th join post-start");
        assert_raw_rejected_and_closed(fifth, "5th join after start");
    }

    // Attack 3: Wrong token reconnect (both same-length and different-length tokens).
    for (label, bad_token) in [
        ("wrong token same len", "0".repeat(tokens[2].len())),
        ("wrong token short", "deadbeef".to_string()),
        ("wrong token empty", String::new()),
        ("seat 1 token used for seat 2", tokens[1].clone()),
    ] {
        let mut rogue = raw_connect(pod.addr);
        let frame = encode_wire_frame(
            2,
            1,
            0,
            &WireMessage::Reconnect {
                seat: 2,
                token: bad_token,
            },
            MAX_PAYLOAD_BYTES,
        )
        .expect("encode bad reconnect");
        rogue.write_all(&frame).expect("write bad reconnect");
        assert_raw_rejected_and_closed(rogue, label);
    }

    // Attack 4: Header claims seat 1 while reconnecting as seat 2 (even with seat 2's valid token!).
    {
        let mut rogue = raw_connect(pod.addr);
        let payload = serde_json::to_vec(&WireMessage::Reconnect {
            seat: 2,
            token: tokens[2].clone(),
        })
        .expect("serialize reconnect");
        let forged = make_raw_header_bytes(PROTOCOL_VERSION, 1, CHANNEL_CONTROL, 1, &payload, None);
        rogue
            .write_all(&forged)
            .expect("write mismatched reconnect");
        assert_raw_rejected_and_closed(rogue, "seat 1 header reconnecting as seat 2");
    }

    // Attack 4b: Authenticated Seat 1 sending Reconnect targeting Seat 2 with Seat 2's valid token.
    {
        let mut seat1_raw = raw_connect(pod.addr);
        let reconn1 = encode_wire_frame(
            1,
            1,
            0,
            &WireMessage::Reconnect {
                seat: 1,
                token: tokens[1].clone(),
            },
            MAX_PAYLOAD_BYTES,
        )
        .expect("encode reconn1");
        seat1_raw.write_all(&reconn1).expect("write reconn1");
        let ack1 = read_raw_frame(&mut seat1_raw)
            .expect("read reconn1 ack")
            .expect("reconn1 frame");
        assert!(matches!(
            ack1.message,
            WireMessage::Reconnected { seat: 1, .. }
        ));

        let hijack = encode_wire_frame(
            1,
            2,
            ack1.header.seq,
            &WireMessage::Reconnect {
                seat: 2,
                token: tokens[2].clone(),
            },
            MAX_PAYLOAD_BYTES,
        )
        .expect("encode hijack reconnect");
        seat1_raw
            .write_all(&hijack)
            .expect("write hijack reconnect");
        assert_raw_rejected_and_closed(seat1_raw, "authenticated seat 1 reconnecting as seat 2");

        // Reconnect seat 1 cleanly so all 4 seats stay present.
        let mut seat1_clean =
            LiveTcpClient::connect_with_timeout(pod.addr, TIMEOUT).expect("rejoin 1");
        seat1_clean
            .send_reconnect(1, &tokens[1])
            .expect("reconnect 1 cleanly");
        wait_for_event(&mut seat1_clean, TIMEOUT, |e| {
            matches!(e, ClientNetEvent::Reconnected { seat: 1, .. })
        });
        clients[1] = seat1_clean;
    }

    // Attack 5: Unauthenticated pre-join Join using header seat_id = 0 instead of 0xFF.
    {
        let mut rogue = raw_connect(pod.addr);
        let payload = serde_json::to_vec(&WireMessage::Join {
            name: "SpoofJoin".to_string(),
            deck_id: DECK_IDS[0].to_string(),
        })
        .expect("serialize spoof join");
        let forged = make_raw_header_bytes(PROTOCOL_VERSION, 0, CHANNEL_CONTROL, 1, &payload, None);
        rogue.write_all(&forged).expect("write spoof join");
        assert_raw_rejected_and_closed(rogue, "join with non-0xFF header seat");
    }

    // Attack 6: Unauthenticated client sending Command / SetReady / StartMatch.
    for (label, msg) in [
        (
            "unauth Command",
            WireMessage::Command {
                payload_json: r#""pass_priority""#.to_string(),
            },
        ),
        ("unauth SetReady", WireMessage::SetReady { ready: true }),
        ("unauth StartMatch", WireMessage::StartMatch),
    ] {
        let mut rogue = raw_connect(pod.addr);
        let frame = encode_wire_frame(SERVER_SEAT_ID, 1, 0, &msg, MAX_PAYLOAD_BYTES)
            .expect("encode unauth msg");
        rogue.write_all(&frame).expect("write unauth msg");
        assert_raw_rejected_and_closed(rogue, label);
    }

    // Attack 7: Spoofed server-only message variants from client.
    for (label, msg) in [
        ("spoof ServerShuttingDown", WireMessage::ServerShuttingDown),
        (
            "spoof PeerDisconnected",
            WireMessage::PeerDisconnected { seat: 0 },
        ),
        (
            "spoof MatchStarted",
            WireMessage::MatchStarted {
                snapshot_json: "{}".to_string(),
            },
        ),
    ] {
        let mut rogue = raw_connect(pod.addr);
        let frame = encode_wire_frame(SERVER_SEAT_ID, 1, 0, &msg, MAX_PAYLOAD_BYTES)
            .expect("encode spoof server msg");
        rogue.write_all(&frame).expect("write spoof server msg");
        assert_raw_rejected_and_closed(rogue, label);
    }

    // Attack 8: Authenticated Seat 0 sending a frame header claiming seat_id = 1!
    // Reclaim seat 0 on a raw socket so we can forge header seat_id = 1 on an authenticated conn.
    {
        let mut seat0_raw = raw_connect(pod.addr);
        let reconn0 = encode_wire_frame(
            0,
            1,
            0,
            &WireMessage::Reconnect {
                seat: 0,
                token: tokens[0].clone(),
            },
            MAX_PAYLOAD_BYTES,
        )
        .expect("encode reconn0");
        seat0_raw.write_all(&reconn0).expect("write reconn0");
        let ack = read_raw_frame(&mut seat0_raw)
            .expect("read reconn0 ack")
            .expect("reconn0 frame");
        assert!(matches!(
            ack.message,
            WireMessage::Reconnected { seat: 0, .. }
        ));

        // Forged Command frame claiming seat_id = 1 from authenticated Seat 0 socket.
        let payload = serde_json::to_vec(&WireMessage::Command {
            payload_json: r#""pass_priority""#.to_string(),
        })
        .expect("serialize cmd");
        let forged = make_raw_header_bytes(PROTOCOL_VERSION, 1, CHANNEL_SYNC, 2, &payload, None);
        seat0_raw.write_all(&forged).expect("write forged header");
        assert_raw_rejected_and_closed(seat0_raw, "seat 0 forging header seat_id=1");
    }

    // Reconnect Seat 0 legitimately and confirm all 4 seats still live & healthy.
    let mut seat0_clean = LiveTcpClient::connect_with_timeout(pod.addr, TIMEOUT).expect("rejoin 0");
    seat0_clean
        .send_reconnect(0, &tokens[0])
        .expect("reconnect 0 cleanly");
    wait_for_event(&mut seat0_clean, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Reconnected { seat: 0, .. })
    });
    clients[0] = seat0_clean;

    for (idx, c) in clients.iter_mut().enumerate() {
        verify_ping_pong(c, 3000 + idx as u64, &format!("post-attack seat {idx}"));
    }

    assert!(pod.is_alive());
    pod.assert_no_panic_in_stderr();
    pod.shutdown_and_assert_no_orphan();
}

#[test]
fn real_binary_malformed_adversarial_frame_storm_under_live_load() {
    let Some(bin) = resolve_game_app_bin() else {
        return;
    };
    let mut pod = SpawnedPod::spawn(&bin, 4, 0);
    let (mut clients, _tokens) = connect_and_join_four(pod.addr);
    ready_and_start_four(&mut clients);
    keep_all_hands(&mut clients);

    let addr = pod.addr;
    let valid_ping = encode_wire_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &WireMessage::Ping { nonce: 77 },
        MAX_PAYLOAD_BYTES,
    )
    .expect("encode valid ping");

    let mut payloads: Vec<(&'static str, Vec<u8>)> = Vec::new();

    // 1. Bad magic bytes
    payloads.push(("bad magic", b"NOPE\x01\x00\xff\x03\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00".to_vec()));

    // 2. Wrong protocol versions
    for (label, ver) in [
        ("version 0", 0u16),
        ("version 2", 2u16),
        ("version max", u16::MAX),
    ] {
        payloads.push((
            label,
            make_raw_header_bytes(ver, SERVER_SEAT_ID, CHANNEL_CONTROL, 1, b"{}", None),
        ));
    }

    // 3. Invalid header seat IDs
    for (label, bad_seat) in [("seat 4", 4u8), ("seat 42", 42u8), ("seat 0xFE", 0xFEu8)] {
        payloads.push((
            label,
            make_raw_header_bytes(PROTOCOL_VERSION, bad_seat, CHANNEL_CONTROL, 1, b"{}", None),
        ));
    }

    // 4. Flipped checksum bit
    let mut bad_crc = valid_ping.clone();
    bad_crc[HEADER_LEN - 1] ^= 0x01;
    payloads.push(("flipped checksum bit", bad_crc));

    // 5. Truncated header (10 bytes and 35 bytes)
    payloads.push(("truncated header 10", valid_ping[..10].to_vec()));
    payloads.push(("truncated header 35", valid_ping[..35].to_vec()));

    // 6. Truncated payload (declares 100 bytes, sends 12)
    let mut trunc_payload = make_raw_header_bytes(
        PROTOCOL_VERSION,
        SERVER_SEAT_ID,
        CHANNEL_CONTROL,
        1,
        &[b'x'; 100],
        None,
    );
    trunc_payload.truncate(HEADER_LEN + 12);
    payloads.push(("truncated payload", trunc_payload));

    // 7. Oversized payload_len > MAX_PAYLOAD_BYTES
    payloads.push((
        "oversized payload_len +1",
        make_raw_header_bytes(
            PROTOCOL_VERSION,
            SERVER_SEAT_ID,
            CHANNEL_CONTROL,
            1,
            b"",
            Some((MAX_PAYLOAD_BYTES + 1) as u32),
        ),
    ));
    payloads.push((
        "oversized payload_len u32::MAX",
        make_raw_header_bytes(
            PROTOCOL_VERSION,
            SERVER_SEAT_ID,
            CHANNEL_CONTROL,
            1,
            b"",
            Some(u32::MAX),
        ),
    ));

    // 8. Invalid UTF-8 JSON inside valid checksum frame
    let invalid_utf8 = vec![0xFF, 0xFE, 0x80, 0xC3, 0x28];
    payloads.push((
        "invalid UTF-8 json",
        encode_raw_frame(
            SERVER_SEAT_ID,
            CHANNEL_CONTROL,
            1,
            0,
            &invalid_utf8,
            MAX_PAYLOAD_BYTES,
        )
        .expect("encode invalid utf8 raw"),
    ));

    // 9. Empty payload with valid checksum
    payloads.push((
        "empty payload",
        encode_raw_frame(
            SERVER_SEAT_ID,
            CHANNEL_CONTROL,
            1,
            0,
            b"",
            MAX_PAYLOAD_BYTES,
        )
        .expect("encode empty payload raw"),
    ));

    // 10. Valid JSON with unknown WireMessage variant
    payloads.push((
        "unknown json variant",
        encode_raw_frame(
            SERVER_SEAT_ID,
            CHANNEL_CONTROL,
            1,
            0,
            br#"{"type":"pwn_server"}"#,
            MAX_PAYLOAD_BYTES,
        )
        .expect("encode unknown variant raw"),
    ));

    // 11. Unframed flood exceeding read_buf cap (MAX_PAYLOAD_BYTES * 4 + 1024)
    payloads.push(("unframed flood", vec![b'A'; MAX_PAYLOAD_BYTES * 4 + 1024]));

    // 12. Valid Ping followed immediately by bad magic in same write
    let mut coalesced_bad = valid_ping.clone();
    coalesced_bad.extend_from_slice(&FRAME_MAGIC);
    coalesced_bad.extend_from_slice(b"\x99\x99\x99\x99");
    payloads.push(("valid ping + bad tail", coalesced_bad));

    // Fire ALL rogue attacks concurrently across multiple waves while legit seats keep playing!
    let handles: Vec<_> = payloads
        .into_iter()
        .map(|(label, bytes)| {
            thread::spawn(move || {
                for _wave in 0..3 {
                    if let Ok(mut stream) = TcpStream::connect_timeout(&addr, TIMEOUT) {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                        let _ = stream.write_all(&bytes);
                        let _ = stream.flush();
                        // Briefly drain any Error reply and close.
                        let mut sink = [0u8; 512];
                        let _ = stream.read(&mut sink);
                    } else {
                        panic!("storm failed to connect for {label}");
                    }
                }
            })
        })
        .collect();

    // Legitimate seats keep pinging & chatting DURING the storm.
    for round in 0..5 {
        clients[round % 4]
            .send_command_json(format!(
                r#"{{"chat_emote":{{"emote_id":"calm","message":"storm-round-{round}"}}}}"#
            ))
            .expect("legit emote during storm");
        for (idx, c) in clients.iter_mut().enumerate() {
            verify_ping_pong(
                c,
                4000 + round as u64 * 10 + idx as u64,
                &format!("storm round {round} seat {idx}"),
            );
        }
    }

    for h in handles {
        h.join().expect("storm worker thread panicked");
    }

    // Confirm all 4 legit clients remain connected and synced after storm.
    for (idx, c) in clients.iter_mut().enumerate() {
        assert!(
            c.is_connected(),
            "seat {idx} disconnected during malformed storm"
        );
        verify_ping_pong(c, 4999 + idx as u64, &format!("post-storm seat {idx}"));
    }

    assert!(pod.is_alive(), "server must survive malformed frame storm");
    pod.assert_no_panic_in_stderr();
    pod.shutdown_and_assert_no_orphan();
}

#[test]
fn real_binary_slowloris_partial_frame_disconnect_and_held_open() {
    let Some(bin) = resolve_game_app_bin() else {
        return;
    };
    let mut pod = SpawnedPod::spawn(&bin, 4, 0);

    // Phase A: 16 rapid partial-frame hang-ups (10 bytes then close).
    for _ in 0..16 {
        let mut s = raw_connect(pod.addr);
        let partial = b"EFNT\x01\x00\xff\x03\x01\x00";
        s.write_all(partial).expect("write 10 partial header bytes");
        drop(s);
    }

    // Phase B: 8 slowloris sockets holding 10 partial header bytes open simultaneously.
    let mut held_sockets = Vec::new();
    for _ in 0..8 {
        let mut s = raw_connect(pod.addr);
        let partial = b"EFNT\x01\x00\xff\x03\x01\x00";
        s.write_all(partial).expect("write held partial bytes");
        held_sockets.push(s);
    }

    // Server must remain responsive while slowloris sockets sit open.
    let mut legit = LiveTcpClient::connect_with_timeout(pod.addr, TIMEOUT).expect("legit connect");
    legit
        .send_join("ResilientPlayer", DECK_IDS[0])
        .expect("legit join");
    wait_for_event(&mut legit, TIMEOUT, |e| {
        matches!(e, ClientNetEvent::Connected { seat: 0, .. })
    });
    verify_ping_pong(&mut legit, 5001, "during slowloris");

    thread::sleep(Duration::from_millis(600));

    // Check whether server proactively reaps idle partial-frame slowloris sockets.
    let mut closed_by_server = 0usize;
    for s in &mut held_sockets {
        let mut b = [0u8; 16];
        let _ = s.set_read_timeout(Some(Duration::from_millis(50)));
        match s.read(&mut b) {
            Ok(0) => closed_by_server += 1,
            Err(err)
                if err.kind() == ErrorKind::ConnectionReset
                    || err.kind() == ErrorKind::BrokenPipe =>
            {
                closed_by_server += 1;
            }
            _ => {}
        }
    }
    if closed_by_server == 0 {
        eprintln!(
            "FINDING [slowloris-no-timeout]: 0/8 idle partial-frame sockets were reaped after 600ms (no idle read timeout / no unauth conn cap)"
        );
    }

    verify_ping_pong(&mut legit, 5002, "after slowloris wait");
    drop(held_sockets);

    assert!(pod.is_alive());
    pod.assert_no_panic_in_stderr();
    pod.shutdown_and_assert_no_orphan();
}

#[test]
fn real_binary_rapid_join_leave_churn_before_start() {
    let Some(bin) = resolve_game_app_bin() else {
        return;
    };
    let mut pod = SpawnedPod::spawn(&bin, 4, 0);

    let mut succeeded = 0usize;
    let mut failure_detail: Option<String> = None;

    for cycle in 0..20 {
        let mut client =
            LiveTcpClient::connect_with_timeout(pod.addr, TIMEOUT).expect("churn connect");
        client
            .send_join(
                format!("ChurnPlayer{cycle}"),
                DECK_IDS[cycle % DECK_IDS.len()],
            )
            .expect("churn send join");
        let ev = wait_for_event(&mut client, TIMEOUT, |e| {
            matches!(
                e,
                ClientNetEvent::Connected { .. }
                    | ClientNetEvent::Error { .. }
                    | ClientNetEvent::Disconnected { .. }
            )
        });
        match ev {
            ClientNetEvent::Connected { .. } => {
                succeeded += 1;
                client.send_leave().expect("send Leave");
                client.disconnect();
                thread::sleep(Duration::from_millis(20));
            }
            other => {
                failure_detail = Some(format!("cycle {cycle} failed: {other:?}"));
                break;
            }
        }
    }

    assert!(pod.is_alive(), "server must survive join/leave churn");
    pod.assert_no_panic_in_stderr();
    pod.shutdown_and_assert_no_orphan();

    assert_eq!(
        succeeded, 20,
        "expected all 20 pre-start join/leave cycles to reuse slots cleanly, got {succeeded}/20 ({failure_detail:?})"
    );
}

#[test]
fn real_binary_channel_id_and_seq_replay_probe() {
    let Some(bin) = resolve_game_app_bin() else {
        return;
    };
    let mut pod = SpawnedPod::spawn(&bin, 4, 0);

    let mut raw = raw_connect(pod.addr);
    let payload = serde_json::to_vec(&WireMessage::Ping { nonce: 901 }).expect("serialize ping");

    // Probe 1: bogus channel_id (99) is rejected with an Error frame.
    let bad_chan_frame =
        make_raw_header_bytes(PROTOCOL_VERSION, SERVER_SEAT_ID, 99u8, 1u64, &payload, None);
    raw.write_all(&bad_chan_frame)
        .expect("write bogus channel frame");
    let bad_chan_resp = read_raw_frame(&mut raw);
    assert!(
        !matches!(
            bad_chan_resp,
            Ok(Some(WireFrame {
                message: WireMessage::Pong { nonce: 901 },
                ..
            }))
        ),
        "server must reject bogus channel_id=99, got {bad_chan_resp:?}"
    );

    // Probe 2: duplicate/replayed seq (1 -> 1) and decreasing seq (2 -> 1) are rejected on fresh sockets.
    for (label, first_seq, bad_seq) in [
        ("replayed seq 1", 1u64, 1u64),
        ("decreasing seq 1", 2u64, 1u64),
    ] {
        let mut s = raw_connect(pod.addr);
        let ok_frame = make_raw_header_bytes(
            PROTOCOL_VERSION,
            SERVER_SEAT_ID,
            CHANNEL_CONTROL,
            first_seq,
            &payload,
            None,
        );
        s.write_all(&ok_frame).expect("write initial ping");
        let ok_resp = read_raw_frame(&mut s);
        assert!(
            matches!(
                ok_resp,
                Ok(Some(WireFrame {
                    message: WireMessage::Pong { nonce: 901 },
                    ..
                }))
            ),
            "expected Pong for valid initial {first_seq}, got {ok_resp:?}"
        );
        let bad_frame = make_raw_header_bytes(
            PROTOCOL_VERSION,
            SERVER_SEAT_ID,
            CHANNEL_CONTROL,
            bad_seq,
            &payload,
            None,
        );
        let _ = s.write_all(&bad_frame);
        let bad_resp = read_raw_frame(&mut s);
        assert!(
            !matches!(
                bad_resp,
                Ok(Some(WireFrame {
                    message: WireMessage::Pong { nonce: 901 },
                    ..
                }))
            ),
            "server must reject {label}, got {bad_resp:?}"
        );
    }

    assert!(pod.is_alive());
    pod.assert_no_panic_in_stderr();
    pod.shutdown_and_assert_no_orphan();
}

#[test]
fn real_binary_sigterm_graceful_shutdown_probe() {
    let Some(bin) = resolve_game_app_bin() else {
        return;
    };
    let mut pod = SpawnedPod::spawn(&bin, 4, 0);
    let mut raw = raw_connect(pod.addr);
    let join = encode_wire_frame(
        SERVER_SEAT_ID,
        1,
        0,
        &WireMessage::Join {
            name: "ShutdownWatch".to_string(),
            deck_id: DECK_IDS[0].to_string(),
        },
        MAX_PAYLOAD_BYTES,
    )
    .expect("encode join");
    raw.write_all(&join).expect("write join");
    let welcome = read_raw_frame(&mut raw)
        .expect("read welcome")
        .expect("welcome frame");
    assert!(matches!(
        welcome.message,
        WireMessage::Welcome { seat: 0, .. }
    ));

    // Send SIGTERM without unsafe code via /bin/kill.
    let pid = pod.pid();
    let status = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status()
        .expect("invoke kill -TERM");
    assert!(status.success(), "kill -TERM should succeed");

    let mut saw_shutdown_frame = false;
    let deadline = Instant::now() + SHORT_TIMEOUT;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while Instant::now() < deadline {
        match raw.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                while let Ok(Some(f)) = try_pop_frame(&mut buf, MAX_PAYLOAD_BYTES) {
                    if matches!(f.message, WireMessage::ServerShuttingDown) {
                        saw_shutdown_frame = true;
                    }
                }
            }
            Err(_) => break,
        }
    }
    let exit_status = pod.child.wait().expect("wait after SIGTERM");
    eprintln!("INFO: SIGTERM exit={exit_status:?}, saw_ServerShuttingDown={saw_shutdown_frame}");
    if !saw_shutdown_frame {
        eprintln!(
            "FINDING [sigterm-no-graceful-shutdown]: server exited on SIGTERM without emitting WireMessage::ServerShuttingDown"
        );
    }
}
