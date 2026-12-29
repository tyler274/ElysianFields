#![forbid(unsafe_code)]
//! G146.25 offline loopback smoke E2E for `ef-multiplayer-pod-server`:
//! - Binds a real `127.0.0.1:0` TCP listener thread with clean shutdown
//! - Serves HTTP `/health` probe + real `EFNT` framed `ReconnectRequest` / `SyncFrame` exchanges
//! - Verifies closed-decklist fog-of-war, 4-seat priority pass, forged/wrong-seat token rejection,
//!   valid reconnect catch-up recovery, and zero leaked threads
//! - Verifies control/invisible/bidi rejection on `pod_id`, seat metadata, and `spectator_id`

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use ef_commander_lobby::{DecklistPrivacyMode, Rule0Agreement};
use ef_multiplayer_pod_server::{
    PodAction, PodConfig, PodDirectoryHost, PodSeatDeckSnapshot, PodServer, PodServerError,
    ReconnectRequest, redact_pod_seat_snapshot,
};
use ef_net_session_sync::SeatZoneState;
use ef_net_transport::{
    FRAME_MAGIC, FramedPacket, HEADER_LEN, PacketHeader, SERVER_SEAT_ID, TransportPayload,
    decode_frame, encode_frame,
};

fn make_zones(seat: usize) -> SeatZoneState {
    SeatZoneState {
        seat_index: seat,
        display_name: format!("SmokePilot{seat}"),
        life: 40,
        commander_tax: 0,
        hand: vec![format!("SECRET_HAND_{seat}")],
        library: vec![format!("SECRET_LIB_{seat}")],
        battlefield: vec![format!("PUBLIC_BF_{seat}")],
        graveyard: Vec::new(),
        exile_face_up: Vec::new(),
        exile_face_down: vec![format!("SECRET_EXILE_{seat}")],
        command_zone: vec![format!("PUBLIC_CMD_{seat}")],
        stack: Vec::new(),
    }
}

fn read_exact_frame(stream: &mut TcpStream) -> Vec<u8> {
    let mut header_buf = [0u8; HEADER_LEN];
    stream.read_exact(&mut header_buf).expect("read header");
    let header = PacketHeader::from_bytes(&header_buf).expect("parse header");
    let mut full = Vec::with_capacity(HEADER_LEN + header.payload_len as usize);
    full.extend_from_slice(&header_buf);
    if header.payload_len > 0 {
        let mut body = vec![0u8; header.payload_len as usize];
        stream.read_exact(&mut body).expect("read body");
        full.extend_from_slice(&body);
    }
    full
}

#[test]
fn loopback_pod_server_health_framed_reconnect_privacy_and_clean_shutdown() {
    let mut host = PodDirectoryHost::new("host-smoke");
    let cfg = PodConfig::new("pod-smoke-1", 4).expect("valid pod config");
    host.create_pod(cfg).expect("create pod");

    let mut tokens = Vec::with_capacity(4);
    {
        let pod = host.pod_mut("pod-smoke-1").expect("pod lookup");
        for seat in 0..4 {
            let tok = pod
                .join_seat(
                    seat,
                    format!("SmokePilot{seat}"),
                    format!("ClosedDeck{seat}"),
                    format!("PUBLIC_CMD_{seat}"),
                    make_zones(seat),
                )
                .expect("join seat");
            tokens.push(tok);
        }
        pod.propose_rule0(Rule0Agreement::default())
            .expect("propose rule0");
        for seat in 0..4 {
            let _ = pod.vote_rule0(seat, true).expect("vote yes");
        }
        let _ = pod.lock_rule0().expect("lock rule0");
        for seat in 0..4 {
            pod.set_ready(seat, true).expect("ready seat");
        }
        let _ = pod.start_match().expect("start match");
        pod.register_spectator("spectator-smoke")
            .expect("register spectator");

        // Closed decklist redaction holds across all non-owners and spectators.
        let snap = PodSeatDeckSnapshot {
            pod_id: 1,
            seat_id: 2,
            commanders: vec![11],
            decklist_cards: vec![11, 22, 33],
            hand_cards: vec![44],
            library_top: Some(55),
            deck_count: 99,
            hand_count: 1,
        };
        for viewer in [Some(0), Some(1), Some(3), None] {
            let proj = redact_pod_seat_snapshot(
                &snap,
                1,
                viewer,
                false,
                DecklistPrivacyMode::HostValidationOnly,
            )
            .expect("redact snapshot");
            assert!(proj.redacted);
            assert!(proj.decklist_cards.is_empty());
            assert!(proj.hand_cards.is_empty());
            assert_eq!(proj.library_top, None);
        }

        // Priority pass cycle advances cleanly across all 4 seats.
        for seat in 0..4 {
            let _ = pod
                .submit_action(seat, PodAction::PassPriority)
                .expect("pass priority");
        }
        let _ = pod.submit_action(0, PodAction::EndTurn).expect("end turn");
        let _ = pod.disconnect_seat(1).expect("disconnect seat 1");
    }

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    listener
        .set_nonblocking(true)
        .expect("set nonblocking listener");

    let stop = Arc::new(AtomicBool::new(false));
    let stop_srv = Arc::clone(&stop);
    let shared_host = Arc::new(Mutex::new(host));
    let host_srv = Arc::clone(&shared_host);

    let handle = thread::spawn(move || {
        while !stop_srv.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream
                        .set_read_timeout(Some(Duration::from_secs(2)))
                        .expect("read timeout");
                    let mut peek = [0u8; 4];
                    if stream.peek(&mut peek).is_err() {
                        continue;
                    }
                    if &peek == b"GET " {
                        let mut req = [0u8; 256];
                        let _ = stream.read(&mut req);
                        let guard = host_srv.lock().expect("lock host");
                        let body = format!(
                            "{{\"status\":\"ok\",\"active_matches\":{}}}",
                            guard.active_match_count()
                        );
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        let _ = stream.flush();
                    } else if peek == FRAME_MAGIC {
                        let raw = read_exact_frame(&mut stream);
                        let pkt = decode_frame(&raw).expect("decode client frame");
                        let reply = match pkt.payload {
                            TransportPayload::ReconnectRequest {
                                seat_index,
                                last_acked_seq,
                                resume_token,
                            } => {
                                let mut guard = host_srv.lock().expect("lock host");
                                let pod = guard.pod_mut("pod-smoke-1").expect("pod");
                                match pod.reconnect_seat(&ReconnectRequest {
                                    pod_id: "pod-smoke-1".to_owned(),
                                    seat_index,
                                    last_seen_seq: last_acked_seq,
                                    resume_token,
                                }) {
                                    Ok(catchup) => FramedPacket::new(
                                        SERVER_SEAT_ID,
                                        catchup.server_seq,
                                        last_acked_seq,
                                        TransportPayload::SyncFrame(catchup.sync_packet),
                                    )
                                    .expect("build ok reply"),
                                    Err(err) => FramedPacket::new(
                                        SERVER_SEAT_ID,
                                        0,
                                        last_acked_seq,
                                        TransportPayload::DisconnectNotice {
                                            seat_index,
                                            last_seq: u64::from(!err.to_string().is_empty()),
                                        },
                                    )
                                    .expect("build reject reply"),
                                }
                            }
                            _ => FramedPacket::new(
                                SERVER_SEAT_ID,
                                0,
                                0,
                                TransportPayload::DisconnectNotice {
                                    seat_index: 0,
                                    last_seq: 0,
                                },
                            )
                            .expect("build default reply"),
                        };
                        let encoded = encode_frame(&reply).expect("encode reply");
                        let _ = stream.write_all(&encoded);
                        let _ = stream.flush();
                    }
                }
                Err(ref err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
    });

    // 1. HTTP /health smoke check.
    {
        let mut http = TcpStream::connect(addr).expect("connect health");
        http.write_all(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .expect("send health");
        let mut buf = String::new();
        http.read_to_string(&mut buf).expect("read health");
        assert!(buf.is_ascii());
        assert!(buf.starts_with("HTTP/1.1 200 OK"));
        assert!(buf.contains("\"active_matches\":1"));
    }

    // 2. Forged resume token rejected over real EFNT TCP framing.
    {
        let mut cli = TcpStream::connect(addr).expect("connect forged");
        let req = FramedPacket::new(
            1,
            1,
            0,
            TransportPayload::ReconnectRequest {
                seat_index: 1,
                last_acked_seq: 0,
                resume_token: "0000000000000000".to_owned(),
            },
        )
        .expect("forged pkt");
        cli.write_all(&encode_frame(&req).expect("encode forged"))
            .expect("send forged");
        let resp = decode_frame(&read_exact_frame(&mut cli)).expect("decode forged reply");
        assert!(matches!(
            resp.payload,
            TransportPayload::DisconnectNotice { seat_index: 1, .. }
        ));
    }

    // 3. Wrong-seat resume token rejected over real EFNT TCP framing.
    {
        let mut cli = TcpStream::connect(addr).expect("connect wrong-seat");
        let req = FramedPacket::new(
            1,
            2,
            0,
            TransportPayload::ReconnectRequest {
                seat_index: 1,
                last_acked_seq: 0,
                resume_token: tokens[0].clone(),
            },
        )
        .expect("wrong-seat pkt");
        cli.write_all(&encode_frame(&req).expect("encode wrong-seat"))
            .expect("send wrong-seat");
        let resp = decode_frame(&read_exact_frame(&mut cli)).expect("decode wrong-seat reply");
        assert!(matches!(
            resp.payload,
            TransportPayload::DisconnectNotice { seat_index: 1, .. }
        ));
    }

    // 4. Valid resume token restores seat 1 cleanly with zero foreign secret leaks.
    {
        let mut cli = TcpStream::connect(addr).expect("connect valid");
        let req = FramedPacket::new(
            1,
            3,
            0,
            TransportPayload::ReconnectRequest {
                seat_index: 1,
                last_acked_seq: 0,
                resume_token: tokens[1].clone(),
            },
        )
        .expect("valid pkt");
        cli.write_all(&encode_frame(&req).expect("encode valid"))
            .expect("send valid");
        let raw_resp = read_exact_frame(&mut cli);
        let resp = decode_frame(&raw_resp).expect("decode valid reply");
        assert!(matches!(resp.payload, TransportPayload::SyncFrame(_)));
        let wire_text = String::from_utf8_lossy(&raw_resp);
        assert!(wire_text.contains("SECRET_HAND_1"));
        for other in [0_usize, 2, 3] {
            assert!(!wire_text.contains(&format!("SECRET_HAND_{other}")));
            assert!(!wire_text.contains(&format!("SECRET_LIB_{other}")));
            assert!(!wire_text.contains(&format!("SECRET_EXILE_{other}")));
            assert!(!wire_text.contains(&tokens[other]));
        }
    }

    // 5. Clean shutdown with joined listener thread.
    stop.store(true, Ordering::Release);
    handle.join().expect("listener thread exited cleanly");
    assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(100)).is_err());
}

#[test]
fn pod_server_rejects_control_invisible_and_bidi_identifiers() {
    for bad in [
        "",
        "   ",
        "pod\0id",
        "pod\x1bid",
        "pod\u{202E}di",
        "pod\u{200B}",
    ] {
        assert!(matches!(
            PodConfig::new(bad, 4),
            Err(PodServerError::InvalidIdentifier {
                field: "pod_id",
                ..
            })
        ));
    }

    let mut pod = PodServer::new(PodConfig::new("clean-pod", 4).expect("cfg")).expect("pod");
    for bad in [
        "bad\nname",
        "bad\u{0085}name",
        "bad\u{202E}name",
        "bad\u{FEFF}",
    ] {
        assert!(matches!(
            pod.join_seat(0, bad, "deck", "cmd", make_zones(0)),
            Err(PodServerError::InvalidIdentifier {
                field: "display_name",
                ..
            })
        ));
        assert!(matches!(
            pod.join_seat(0, "pilot", bad, "cmd", make_zones(0)),
            Err(PodServerError::InvalidIdentifier {
                field: "deck_name",
                ..
            })
        ));
        assert!(matches!(
            pod.join_seat(0, "pilot", "deck", bad, make_zones(0)),
            Err(PodServerError::InvalidIdentifier {
                field: "commander_name",
                ..
            })
        ));
        assert!(matches!(
            pod.register_spectator(bad),
            Err(PodServerError::InvalidIdentifier {
                field: "spectator_id",
                ..
            })
        ));
    }
}
