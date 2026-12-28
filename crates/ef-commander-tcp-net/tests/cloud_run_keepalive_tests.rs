#![forbid(unsafe_code)]
//! Integration tests for Cloud Run 3600s keepalive scheduling, capped
//! exponential reconnect backoff, 64-slot cursor resume guard, and
//! pre-allocation EFNT frame header DoS rejection.

use ef_commander_tcp_net::{
    CLOUD_RUN_MAX_SESSION_TIMEOUT_MS, DEFAULT_HEARTBEAT_INTERVAL_MS, FRAME_MAGIC, FrameGuardError,
    HEADER_LEN, KEEPALIVE_KANI_HARNESS_COUNT, KeepaliveAction, KeepaliveConfig,
    KeepaliveConfigError, KeepaliveScheduler, MAX_PAYLOAD_BYTES, PROTOCOL_VERSION,
    RESUME_REPLAY_WINDOW_SIZE, ReconnectBackoffState, ReconnectDecision, ResumeCursorGuard,
    ResumeSeqDecision, capped_exponential_backoff_ms, validate_frame_header_before_alloc,
};

fn build_efnt_header(version: u16, payload_len: u32) -> [u8; HEADER_LEN] {
    let mut hdr = [0u8; HEADER_LEN];
    hdr[0..4].copy_from_slice(&FRAME_MAGIC);
    hdr[4..6].copy_from_slice(&version.to_le_bytes());
    hdr[24..28].copy_from_slice(&payload_len.to_le_bytes());
    hdr
}

#[test]
fn keepalive_scheduler_pings_detects_idle_and_proactively_reconnects_before_3600s() {
    assert_eq!(KEEPALIVE_KANI_HARNESS_COUNT, 4);
    let cfg = KeepaliveConfig::default();
    assert!(cfg.is_valid());
    assert_eq!(
        KeepaliveScheduler::try_new(
            KeepaliveConfig {
                ping_interval_ms: 0,
                ..cfg
            },
            0
        ),
        Err(KeepaliveConfigError)
    );
    let mut bad_sched = KeepaliveScheduler::new(
        KeepaliveConfig {
            ping_interval_ms: 0,
            ..cfg
        },
        0,
    );
    assert_eq!(
        bad_sched.poll(0),
        KeepaliveAction::IdleTimeoutDisconnect { idle_ms: 0 }
    );
    let mut sched = KeepaliveScheduler::try_new(cfg, 1_000).expect("valid config");

    assert_eq!(sched.poll(1_000), KeepaliveAction::Healthy);
    assert_eq!(
        sched.poll(1_000 + DEFAULT_HEARTBEAT_INTERVAL_MS),
        KeepaliveAction::SendPing {
            next_ping_at_ms: 1_000 + 2 * DEFAULT_HEARTBEAT_INTERVAL_MS,
        }
    );
    assert_eq!(sched.pings_sent(), 1);
    sched.on_rx_activity(1_000 + DEFAULT_HEARTBEAT_INTERVAL_MS + 100, true);
    assert_eq!(sched.pongs_received(), 1);

    // Advance near 3600s while keeping peer alive -> proactive reconnect triggers.
    let near_end = 1_000 + CLOUD_RUN_MAX_SESSION_TIMEOUT_MS - 30_000;
    sched.on_rx_activity(near_end - 500, false);
    assert_eq!(
        sched.poll(near_end),
        KeepaliveAction::ProactiveReconnectBeforeTimeout {
            remaining_ms: 30_000
        }
    );

    // Exceed idle timeout -> idle disconnect triggers before any ping.
    let mut idle_sched = KeepaliveScheduler::new(cfg, 0);
    assert_eq!(
        idle_sched.poll(cfg.idle_timeout_ms),
        KeepaliveAction::IdleTimeoutDisconnect {
            idle_ms: cfg.idle_timeout_ms,
        }
    );

    // Non-pong traffic must not suppress pong-ACK timeout once a ping is awaiting reply.
    let mut half_dead = KeepaliveScheduler::try_new(cfg, 0).expect("valid config");
    let ping_at = cfg.ping_interval_ms;
    assert!(matches!(
        half_dead.poll(ping_at),
        KeepaliveAction::SendPing { .. }
    ));
    half_dead.on_rx_activity(ping_at + cfg.idle_timeout_ms - 100, false);
    assert_eq!(
        half_dead.poll(ping_at + cfg.idle_timeout_ms),
        KeepaliveAction::IdleTimeoutDisconnect {
            idle_ms: cfg.idle_timeout_ms,
        }
    );
}

#[test]
fn reconnect_backoff_is_capped_monotone_and_cursor_rejects_replays() {
    assert_eq!(capped_exponential_backoff_ms(0, 500, 30_000), 500);
    assert_eq!(capped_exponential_backoff_ms(1, 500, 30_000), 1_000);
    assert_eq!(capped_exponential_backoff_ms(6, 500, 30_000), 30_000);
    assert_eq!(capped_exponential_backoff_ms(999, 500, 30_000), 30_000);

    let mut backoff = ReconnectBackoffState::new(500, 2_000, 3);
    assert_eq!(
        backoff.next_attempt(),
        ReconnectDecision::ScheduleRetry {
            attempt: 0,
            delay_ms: 500
        }
    );
    assert_eq!(
        backoff.next_attempt(),
        ReconnectDecision::ScheduleRetry {
            attempt: 1,
            delay_ms: 1_000
        }
    );
    assert_eq!(
        backoff.next_attempt(),
        ReconnectDecision::ScheduleRetry {
            attempt: 2,
            delay_ms: 2_000
        }
    );
    assert_eq!(
        backoff.next_attempt(),
        ReconnectDecision::Exhausted { attempts: 3 }
    );
    backoff.reset();
    assert_eq!(backoff.attempts_used(), 0);

    let mut cursor = ResumeCursorGuard::new();
    assert_eq!(cursor.accept_seq(0), ResumeSeqDecision::RejectZero);
    assert_eq!(
        cursor.accept_seq(RESUME_REPLAY_WINDOW_SIZE + 1),
        ResumeSeqDecision::RejectForwardJump {
            highest: 0,
            incoming: 65
        }
    );
    assert_eq!(cursor.accept_seq(12), ResumeSeqDecision::Accept);
    assert_eq!(
        cursor.accept_seq(12),
        ResumeSeqDecision::RejectDuplicate { incoming: 12 }
    );
    assert_eq!(cursor.accept_seq(70), ResumeSeqDecision::Accept);
    assert_eq!(
        cursor.accept_seq(6),
        ResumeSeqDecision::RejectStale {
            highest: 70,
            incoming: 6
        }
    );
    assert_eq!(
        cursor.accept_seq(135),
        ResumeSeqDecision::RejectForwardJump {
            highest: 70,
            incoming: 135
        }
    );
}

#[test]
fn frame_header_guard_rejects_oversized_bad_magic_bad_version_and_truncated_before_alloc() {
    assert_eq!(
        validate_frame_header_before_alloc(&[0u8; 8], MAX_PAYLOAD_BYTES as u32),
        Err(FrameGuardError::TruncatedHeader {
            available: 8,
            required: HEADER_LEN
        })
    );

    let mut bad_magic = build_efnt_header(PROTOCOL_VERSION, 16);
    bad_magic[0] = b'X';
    assert_eq!(
        validate_frame_header_before_alloc(&bad_magic, MAX_PAYLOAD_BYTES as u32),
        Err(FrameGuardError::BadMagic { got: *b"XFNT" })
    );

    let bad_ver = build_efnt_header(99, 16);
    assert_eq!(
        validate_frame_header_before_alloc(&bad_ver, MAX_PAYLOAD_BYTES as u32),
        Err(FrameGuardError::UnsupportedVersion {
            got: 99,
            expected: PROTOCOL_VERSION
        })
    );

    let mut bad_seat = build_efnt_header(PROTOCOL_VERSION, 16);
    bad_seat[6] = 9;
    assert_eq!(
        validate_frame_header_before_alloc(&bad_seat, MAX_PAYLOAD_BYTES as u32),
        Err(FrameGuardError::InvalidSeatId { got: 9 })
    );

    let mut bad_chan = build_efnt_header(PROTOCOL_VERSION, 16);
    bad_chan[7] = 2;
    assert_eq!(
        validate_frame_header_before_alloc(&bad_chan, MAX_PAYLOAD_BYTES as u32),
        Err(FrameGuardError::InvalidChannelId { got: 2 })
    );

    let huge = build_efnt_header(PROTOCOL_VERSION, u32::MAX);
    assert_eq!(
        validate_frame_header_before_alloc(&huge, MAX_PAYLOAD_BYTES as u32),
        Err(FrameGuardError::PayloadTooLarge {
            payload_len: u32::MAX,
            max_allowed: MAX_PAYLOAD_BYTES as u32
        })
    );

    let ok = build_efnt_header(PROTOCOL_VERSION, 256);
    let preview = validate_frame_header_before_alloc(&ok, 1_024).expect("valid header");
    assert_eq!(preview.payload_len, 256);
    assert_eq!(preview.total_frame_len, HEADER_LEN + 256);
}
