//! G144.10 transport-boundary and pre-allocation frame guard QA suite for
//! `ef-commander-tcp-net`.
//!
//! Confirms `ef-commander-tcp-net` accepts typed `SocketAddr` / `ToSocketAddrs`
//! (zero URL/HTTP/WS downgrade paths), rejects invalid server limits, enforces
//! Cloud Run `3600s` keepalive bounds, and rejects malformed `EFNT` headers
//! prior to payload allocation.

#![forbid(unsafe_code)]

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use ef_commander_tcp_net::{
    CHANNEL_SYNC, CLOUD_RUN_MAX_SESSION_TIMEOUT_MS, FRAME_MAGIC, FrameGuardError, HEADER_LEN,
    KeepaliveConfig, LiveTcpPodServer, LobbySnapshot, MAX_PAYLOAD_BYTES, PROTOCOL_VERSION,
    PodCommandHandler, ResumeCursorGuard, ResumeSeqDecision, ServerConfig, ServerLimits,
    validate_frame_header_before_alloc,
};

struct NoopHandler;

impl PodCommandHandler for NoopHandler {
    fn on_join(&mut self, _seat: u8, _name: String, _deck_id: String) -> Result<(), String> {
        Ok(())
    }

    fn on_start_match(&mut self, _requester_seat: u8) -> Result<(), String> {
        Ok(())
    }

    fn on_command(&mut self, _seat: u8, _payload_json: &str) -> Result<(), String> {
        Ok(())
    }

    fn snapshot_json_for_seat(&self, _seat: u8) -> String {
        "{}".to_owned()
    }

    fn lobby_snapshot(&self) -> LobbySnapshot {
        LobbySnapshot {
            pod_id: "g144-noop".to_owned(),
            max_seats: 4,
            host_seat: Some(0),
            match_started: false,
            seats: Vec::new(),
        }
    }

    fn step_bots(&mut self) -> bool {
        false
    }

    fn is_match_started(&self) -> bool {
        false
    }
}

#[test]
fn tcp_server_limits_keepalive_and_frame_header_guard_fail_closed() {
    let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);

    let bad_seats = ServerConfig {
        max_seats: 5,
        ..ServerConfig::default()
    };
    assert!(
        LiveTcpPodServer::bind_with_config(loopback, bad_seats, NoopHandler).is_err(),
        "max_seats > 4 must fail closed"
    );

    let zero_payload = ServerConfig {
        max_payload_bytes: 0,
        ..ServerConfig::default()
    };
    assert!(
        LiveTcpPodServer::bind_with_config(loopback, zero_payload, NoopHandler).is_err(),
        "max_payload_bytes == 0 must fail closed"
    );

    let zero_conns = ServerLimits {
        max_concurrent_connections: 0,
        ..ServerLimits::default()
    };
    assert!(
        LiveTcpPodServer::bind_with_config_and_limits(
            loopback,
            ServerConfig::default(),
            zero_conns,
            NoopHandler,
        )
        .is_err(),
        "max_concurrent_connections == 0 must fail closed"
    );

    let over_cloud_run = KeepaliveConfig {
        session_timeout_ms: CLOUD_RUN_MAX_SESSION_TIMEOUT_MS + 1,
        ..KeepaliveConfig::default()
    };
    assert!(!over_cloud_run.is_valid());
    let zero_ping = KeepaliveConfig {
        ping_interval_ms: 0,
        ..KeepaliveConfig::default()
    };
    assert!(!zero_ping.is_valid());
    assert!(KeepaliveConfig::default().is_valid());

    // Pre-alloc EFNT header guard rejects bad magic, version, seat, channel, and DoS length.
    let mut hdr = [0u8; HEADER_LEN];
    hdr[0..4].copy_from_slice(&FRAME_MAGIC);
    hdr[4..6].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    hdr[6] = 0;
    hdr[7] = CHANNEL_SYNC;
    hdr[24..28].copy_from_slice(&64u32.to_le_bytes());
    assert!(validate_frame_header_before_alloc(&hdr, 1024).is_ok());

    assert!(matches!(
        validate_frame_header_before_alloc(&hdr[..HEADER_LEN - 1], 1024),
        Err(FrameGuardError::TruncatedHeader { .. })
    ));

    let mut bad_magic = hdr;
    bad_magic[0] = b'X';
    assert!(matches!(
        validate_frame_header_before_alloc(&bad_magic, 1024),
        Err(FrameGuardError::BadMagic { .. })
    ));

    let mut bad_ver = hdr;
    bad_ver[4..6].copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(matches!(
        validate_frame_header_before_alloc(&bad_ver, 1024),
        Err(FrameGuardError::UnsupportedVersion { .. })
    ));

    let mut bad_seat = hdr;
    bad_seat[6] = 4;
    assert!(matches!(
        validate_frame_header_before_alloc(&bad_seat, 1024),
        Err(FrameGuardError::InvalidSeatId { got: 4 })
    ));

    let mut bad_chan = hdr;
    bad_chan[7] = 99;
    assert!(matches!(
        validate_frame_header_before_alloc(&bad_chan, 1024),
        Err(FrameGuardError::InvalidChannelId { got: 99 })
    ));

    let mut oversized = hdr;
    oversized[24..28].copy_from_slice(&(MAX_PAYLOAD_BYTES as u32 + 1).to_le_bytes());
    assert!(matches!(
        validate_frame_header_before_alloc(&oversized, u32::MAX),
        Err(FrameGuardError::PayloadTooLarge { .. })
    ));

    let mut cursor = ResumeCursorGuard::new();
    assert_eq!(cursor.accept_seq(0), ResumeSeqDecision::RejectZero);
    assert_eq!(cursor.accept_seq(1), ResumeSeqDecision::Accept);
    assert_eq!(
        cursor.accept_seq(1),
        ResumeSeqDecision::RejectDuplicate { incoming: 1 }
    );
}
