#![forbid(unsafe_code)]
//! Cloud Run `3600s` session keepalive scheduler, capped exponential reconnect
//! backoff with 64-slot cursor resume guard, and pre-allocation `EFNT` frame
//! header DoS bounds validation.
//!
//! Pure integer, zero-float, `wasm32`-clean, and strictly free of wall-clock
//! reads, PRNG state, or unordered maps.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::codec::{
    CHANNEL_CONTROL, CHANNEL_SYNC, FRAME_MAGIC, HEADER_LEN, MAX_PAYLOAD_BYTES, POD_SEAT_COUNT,
    PROTOCOL_VERSION, SERVER_SEAT_ID,
};

/// Maximum Cloud Run v2 HTTP/WebSocket request timeout (`3600s` in ms).
pub const CLOUD_RUN_MAX_SESSION_TIMEOUT_MS: u64 = 3_600_000;

/// Default periodic heartbeat ping interval (`25s` in ms).
pub const DEFAULT_HEARTBEAT_INTERVAL_MS: u64 = 25_000;

/// Default idle disconnect timeout (`90s` in ms).
pub const DEFAULT_IDLE_TIMEOUT_MS: u64 = 90_000;

/// Lead time before Cloud Run `3600s` hard timeout to trigger proactive reconnect (`60s`).
pub const DEFAULT_PROACTIVE_RECONNECT_LEAD_MS: u64 = 60_000;

/// Default initial reconnect delay after socket loss or cold-start wakeup (`500ms`).
pub const DEFAULT_BACKOFF_INITIAL_MS: u64 = 500;

/// Default maximum capped exponential reconnect backoff (`30s`).
pub const DEFAULT_BACKOFF_CAP_MS: u64 = 30_000;

/// Default maximum reconnect attempts before declaring session exhausted.
pub const DEFAULT_MAX_RECONNECT_ATTEMPTS: u32 = 12;

/// Sliding window size for reconnect cursor anti-replay validation.
pub const RESUME_REPLAY_WINDOW_SIZE: u64 = 64;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const KEEPALIVE_KANI_HARNESS_COUNT: usize = 4;

/// Validation error returned when constructing [`KeepaliveScheduler::try_new`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[error("invalid keepalive configuration: intervals must be positive, ordered, and <= 3600s")]
pub struct KeepaliveConfigError;

/// Configuration governing Cloud Run WebSocket/TCP keepalive scheduling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepaliveConfig {
    pub session_timeout_ms: u64,
    pub ping_interval_ms: u64,
    pub idle_timeout_ms: u64,
    pub proactive_reconnect_lead_ms: u64,
}

impl Default for KeepaliveConfig {
    fn default() -> Self {
        Self {
            session_timeout_ms: CLOUD_RUN_MAX_SESSION_TIMEOUT_MS,
            ping_interval_ms: DEFAULT_HEARTBEAT_INTERVAL_MS,
            idle_timeout_ms: DEFAULT_IDLE_TIMEOUT_MS,
            proactive_reconnect_lead_ms: DEFAULT_PROACTIVE_RECONNECT_LEAD_MS,
        }
    }
}

impl KeepaliveConfig {
    /// Returns `true` iff all intervals are positive, ordered, and fit inside
    /// Cloud Run's `3600s` maximum session timeout.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.ping_interval_ms > 0
            && self.idle_timeout_ms > self.ping_interval_ms
            && self.session_timeout_ms <= CLOUD_RUN_MAX_SESSION_TIMEOUT_MS
            && self.session_timeout_ms > self.idle_timeout_ms
            && self.proactive_reconnect_lead_ms < self.session_timeout_ms
    }
}

/// Deterministic action emitted by [`KeepaliveScheduler::poll`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeepaliveAction {
    /// Session is active and within keepalive and timeout bounds.
    Healthy,
    /// Emit a control ping immediately and expect next ping at `next_ping_at_ms`.
    SendPing { next_ping_at_ms: u64 },
    /// Gracefully reconnect before Cloud Run drops the socket at `session_timeout_ms`.
    ProactiveReconnectBeforeTimeout { remaining_ms: u64 },
    /// Peer exceeded idle timeout without traffic; disconnect and enter backoff.
    IdleTimeoutDisconnect { idle_ms: u64 },
}

/// Pure-integer deterministic heartbeat and session-lifetime scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepaliveScheduler {
    config: KeepaliveConfig,
    session_started_ms: u64,
    last_rx_ms: u64,
    next_ping_at_ms: u64,
    awaiting_pong_since_ms: Option<u64>,
    pings_sent: u64,
    pongs_received: u64,
}

impl KeepaliveScheduler {
    /// Creates a validated scheduler anchored at `started_ms`.
    pub const fn try_new(
        config: KeepaliveConfig,
        started_ms: u64,
    ) -> Result<Self, KeepaliveConfigError> {
        if !config.is_valid() {
            return Err(KeepaliveConfigError);
        }
        Ok(Self::new(config, started_ms))
    }

    /// Creates a new scheduler anchored at `started_ms`.
    #[must_use]
    pub const fn new(config: KeepaliveConfig, started_ms: u64) -> Self {
        Self {
            config,
            session_started_ms: started_ms,
            last_rx_ms: started_ms,
            next_ping_at_ms: started_ms.saturating_add(config.ping_interval_ms),
            awaiting_pong_since_ms: None,
            pings_sent: 0,
            pongs_received: 0,
        }
    }

    /// Returns total pings emitted during this session.
    #[must_use]
    pub const fn pings_sent(&self) -> u64 {
        self.pings_sent
    }

    /// Returns total pong frames acknowledged during this session.
    #[must_use]
    pub const fn pongs_received(&self) -> u64 {
        self.pongs_received
    }

    /// Records inbound peer traffic at `now_ms`.
    pub fn on_rx_activity(&mut self, now_ms: u64, is_pong: bool) {
        if now_ms >= self.last_rx_ms {
            self.last_rx_ms = now_ms;
        }
        if is_pong {
            self.awaiting_pong_since_ms = None;
            self.pongs_received = self.pongs_received.saturating_add(1);
        }
    }

    /// Evaluates heartbeat, proactive reconnect, and idle-timeout transitions at `now_ms`.
    pub fn poll(&mut self, now_ms: u64) -> KeepaliveAction {
        if !self.config.is_valid() {
            return KeepaliveAction::IdleTimeoutDisconnect { idle_ms: 0 };
        }

        if let Some(ping_sent_ms) = self.awaiting_pong_since_ms {
            let pong_wait_ms = now_ms.saturating_sub(ping_sent_ms);
            if pong_wait_ms >= self.config.idle_timeout_ms {
                return KeepaliveAction::IdleTimeoutDisconnect {
                    idle_ms: pong_wait_ms,
                };
            }
        }

        let idle_ms = now_ms.saturating_sub(self.last_rx_ms);
        if idle_ms >= self.config.idle_timeout_ms {
            return KeepaliveAction::IdleTimeoutDisconnect { idle_ms };
        }

        let elapsed_ms = now_ms.saturating_sub(self.session_started_ms);
        let remaining_ms = self.config.session_timeout_ms.saturating_sub(elapsed_ms);
        if remaining_ms <= self.config.proactive_reconnect_lead_ms {
            return KeepaliveAction::ProactiveReconnectBeforeTimeout { remaining_ms };
        }

        if now_ms >= self.next_ping_at_ms {
            self.pings_sent = self.pings_sent.saturating_add(1);
            if self.awaiting_pong_since_ms.is_none() {
                self.awaiting_pong_since_ms = Some(now_ms);
            }
            let next = now_ms.saturating_add(self.config.ping_interval_ms);
            self.next_ping_at_ms = next;
            return KeepaliveAction::SendPing {
                next_ping_at_ms: next,
            };
        }

        KeepaliveAction::Healthy
    }
}

/// Computes overflow-safe capped exponential reconnect backoff in milliseconds.
///
/// Always returns a value `<= cap_ms`, monotonically non-decreasing in `attempt`.
#[must_use]
pub const fn capped_exponential_backoff_ms(attempt: u32, initial_ms: u64, cap_ms: u64) -> u64 {
    if cap_ms == 0 {
        return 0;
    }
    let shift = if attempt < 63 { attempt } else { 63 };
    let factor = 1u64 << shift;
    let raw = initial_ms.saturating_mul(factor);
    if raw > cap_ms { cap_ms } else { raw }
}

/// Outcome emitted when requesting the next scale-to-zero reconnect delay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReconnectDecision {
    /// Retry reconnect after waiting `delay_ms`.
    ScheduleRetry { attempt: u32, delay_ms: u64 },
    /// Reconnect attempt cap reached; surface honest offline/error state.
    Exhausted { attempts: u32 },
}

/// Deterministic reconnect backoff state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconnectBackoffState {
    initial_ms: u64,
    cap_ms: u64,
    max_attempts: u32,
    attempts_used: u32,
}

impl Default for ReconnectBackoffState {
    fn default() -> Self {
        Self::new(
            DEFAULT_BACKOFF_INITIAL_MS,
            DEFAULT_BACKOFF_CAP_MS,
            DEFAULT_MAX_RECONNECT_ATTEMPTS,
        )
    }
}

impl ReconnectBackoffState {
    /// Creates a new reconnect backoff state with explicit bounds.
    #[must_use]
    pub const fn new(initial_ms: u64, cap_ms: u64, max_attempts: u32) -> Self {
        Self {
            initial_ms,
            cap_ms,
            max_attempts,
            attempts_used: 0,
        }
    }

    /// Returns the number of retry attempts consumed so far.
    #[must_use]
    pub const fn attempts_used(&self) -> u32 {
        self.attempts_used
    }

    /// Advances to the next reconnect retry delay or reports exhaustion.
    pub fn next_attempt(&mut self) -> ReconnectDecision {
        if self.attempts_used >= self.max_attempts {
            return ReconnectDecision::Exhausted {
                attempts: self.attempts_used,
            };
        }
        let attempt = self.attempts_used;
        let delay_ms = capped_exponential_backoff_ms(attempt, self.initial_ms, self.cap_ms);
        self.attempts_used = self.attempts_used.saturating_add(1);
        ReconnectDecision::ScheduleRetry { attempt, delay_ms }
    }

    /// Resets backoff state after a healthy session is re-established.
    pub fn reset(&mut self) {
        self.attempts_used = 0;
    }
}

/// Outcome of validating a resumed sequence number against the 64-slot cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResumeSeqDecision {
    /// Sequence number is fresh and recorded in the cursor bitmap.
    Accept,
    /// Sequence number `0` is always forbidden.
    RejectZero,
    /// Sequence number was already accepted within the active 64-slot window.
    RejectDuplicate { incoming: u64 },
    /// Sequence number fell behind the active 64-slot sliding window.
    RejectStale { highest: u64, incoming: u64 },
    /// Sequence number jumped more than 64 slots ahead of the cursor.
    RejectForwardJump { highest: u64, incoming: u64 },
}

/// Pure transition function for the 64-slot reconnect anti-replay cursor.
#[must_use]
pub const fn evaluate_resume_cursor(
    highest_seq: u64,
    seen_bitmap: u64,
    incoming: u64,
) -> (ResumeSeqDecision, u64, u64) {
    if incoming == 0 {
        return (ResumeSeqDecision::RejectZero, highest_seq, seen_bitmap);
    }
    if highest_seq == 0 {
        if incoming > RESUME_REPLAY_WINDOW_SIZE {
            return (
                ResumeSeqDecision::RejectForwardJump {
                    highest: 0,
                    incoming,
                },
                highest_seq,
                seen_bitmap,
            );
        }
        return (ResumeSeqDecision::Accept, incoming, 1u64);
    }
    if incoming > highest_seq {
        let delta = incoming - highest_seq;
        if delta > RESUME_REPLAY_WINDOW_SIZE {
            return (
                ResumeSeqDecision::RejectForwardJump {
                    highest: highest_seq,
                    incoming,
                },
                highest_seq,
                seen_bitmap,
            );
        }
        let next_bitmap = if delta == RESUME_REPLAY_WINDOW_SIZE {
            1u64
        } else {
            (seen_bitmap << delta) | 1u64
        };
        return (ResumeSeqDecision::Accept, incoming, next_bitmap);
    }
    let age = highest_seq - incoming;
    if age >= RESUME_REPLAY_WINDOW_SIZE {
        return (
            ResumeSeqDecision::RejectStale {
                highest: highest_seq,
                incoming,
            },
            highest_seq,
            seen_bitmap,
        );
    }
    let bit = 1u64 << age;
    if (seen_bitmap & bit) != 0 {
        return (
            ResumeSeqDecision::RejectDuplicate { incoming },
            highest_seq,
            seen_bitmap,
        );
    }
    (ResumeSeqDecision::Accept, highest_seq, seen_bitmap | bit)
}

/// Stateful 64-slot reconnect cursor guard rejecting stale/replayed frames.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeCursorGuard {
    highest_seq: u64,
    seen_bitmap: u64,
}

impl ResumeCursorGuard {
    /// Creates an empty cursor starting prior to sequence `1`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            highest_seq: 0,
            seen_bitmap: 0,
        }
    }

    /// Returns the highest accepted sequence number.
    #[must_use]
    pub const fn highest_seq(&self) -> u64 {
        self.highest_seq
    }

    /// Evaluates and conditionally records `incoming`.
    pub fn accept_seq(&mut self, incoming: u64) -> ResumeSeqDecision {
        let (decision, next_highest, next_bitmap) =
            evaluate_resume_cursor(self.highest_seq, self.seen_bitmap, incoming);
        self.highest_seq = next_highest;
        self.seen_bitmap = next_bitmap;
        decision
    }
}

/// Validated `EFNT` header metadata safe to use prior to payload allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameHeaderPreview {
    pub magic: [u8; 4],
    pub version: u16,
    pub payload_len: u32,
    pub total_frame_len: usize,
}

/// Rejection reason returned before allocating any payload buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum FrameGuardError {
    /// Fewer than `HEADER_LEN` bytes are available.
    #[error("truncated EFNT header: got {available} bytes, need {required}")]
    TruncatedHeader { available: usize, required: usize },
    /// Leading 4 bytes did not match `FRAME_MAGIC` (`"EFNT"`).
    #[error("invalid EFNT frame magic")]
    BadMagic { got: [u8; 4] },
    /// Protocol version did not match `PROTOCOL_VERSION`.
    #[error("unsupported EFNT protocol version {got} (expected {expected})")]
    UnsupportedVersion { got: u16, expected: u16 },
    /// Seat ID was neither `0..POD_SEAT_COUNT` nor `SERVER_SEAT_ID`.
    #[error("invalid EFNT seat id {got}")]
    InvalidSeatId { got: u8 },
    /// Channel ID was not one of the recognized `CHANNEL_*` constants.
    #[error("invalid EFNT channel id {got}")]
    InvalidChannelId { got: u8 },
    /// Declared payload length exceeded `max_allowed` (DoS pre-alloc guard).
    #[error("EFNT payload length {payload_len} exceeds max allowed {max_allowed}")]
    PayloadTooLarge { payload_len: u32, max_allowed: u32 },
}

/// Validates an `EFNT` header prefix strictly **before** allocating a payload
/// buffer. Enforces exact magic, protocol version, and `payload_len <= max_payload_bytes`.
///
/// Header offsets match `crate::codec::HEADER_LEN` (`36` bytes):
/// - `[0..4]`: `FRAME_MAGIC`
/// - `[4..6]`: `protocol_version` (`u16` LE)
/// - `[24..28]`: `payload_len` (`u32` LE)
pub const fn validate_frame_header_before_alloc(
    raw_prefix: &[u8],
    max_payload_bytes: u32,
) -> Result<FrameHeaderPreview, FrameGuardError> {
    if raw_prefix.len() < HEADER_LEN {
        return Err(FrameGuardError::TruncatedHeader {
            available: raw_prefix.len(),
            required: HEADER_LEN,
        });
    }
    let magic = [raw_prefix[0], raw_prefix[1], raw_prefix[2], raw_prefix[3]];
    if magic[0] != FRAME_MAGIC[0]
        || magic[1] != FRAME_MAGIC[1]
        || magic[2] != FRAME_MAGIC[2]
        || magic[3] != FRAME_MAGIC[3]
    {
        return Err(FrameGuardError::BadMagic { got: magic });
    }
    let version = u16::from_le_bytes([raw_prefix[4], raw_prefix[5]]);
    if version != PROTOCOL_VERSION {
        return Err(FrameGuardError::UnsupportedVersion {
            got: version,
            expected: PROTOCOL_VERSION,
        });
    }
    let seat_id = raw_prefix[6];
    if seat_id != SERVER_SEAT_ID && (seat_id as usize) >= POD_SEAT_COUNT {
        return Err(FrameGuardError::InvalidSeatId { got: seat_id });
    }
    let channel_id = raw_prefix[7];
    if channel_id != CHANNEL_SYNC && channel_id != CHANNEL_CONTROL {
        return Err(FrameGuardError::InvalidChannelId { got: channel_id });
    }
    let payload_len = u32::from_le_bytes([
        raw_prefix[24],
        raw_prefix[25],
        raw_prefix[26],
        raw_prefix[27],
    ]);
    let effective_max = if max_payload_bytes as usize <= MAX_PAYLOAD_BYTES {
        max_payload_bytes
    } else {
        MAX_PAYLOAD_BYTES as u32
    };
    if payload_len > effective_max {
        return Err(FrameGuardError::PayloadTooLarge {
            payload_len,
            max_allowed: effective_max,
        });
    }
    Ok(FrameHeaderPreview {
        magic,
        version,
        payload_len,
        total_frame_len: HEADER_LEN + payload_len as usize,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_backoff_always_capped_and_monotone() {
        let attempt: u32 = kani::any();
        let initial_ms: u64 = kani::any();
        let cap_ms: u64 = kani::any();
        let d0 = capped_exponential_backoff_ms(attempt, initial_ms, cap_ms);
        assert!(d0 <= cap_ms);
        if attempt < u32::MAX {
            let d1 = capped_exponential_backoff_ms(attempt + 1, initial_ms, cap_ms);
            assert!(d1 <= cap_ms);
            assert!(d0 <= d1);
        }
    }

    #[kani::proof]
    fn proof_frame_guard_never_accepts_oversized_payload() {
        let payload_len: u32 = kani::any();
        let max_allowed: u32 = kani::any();
        let mut hdr = [0u8; HEADER_LEN];
        hdr[0] = FRAME_MAGIC[0];
        hdr[1] = FRAME_MAGIC[1];
        hdr[2] = FRAME_MAGIC[2];
        hdr[3] = FRAME_MAGIC[3];
        let ver = PROTOCOL_VERSION.to_le_bytes();
        hdr[4] = ver[0];
        hdr[5] = ver[1];
        hdr[6] = 0;
        hdr[7] = CHANNEL_SYNC;
        let len_bytes = payload_len.to_le_bytes();
        hdr[24] = len_bytes[0];
        hdr[25] = len_bytes[1];
        hdr[26] = len_bytes[2];
        hdr[27] = len_bytes[3];

        let effective_max = if max_allowed as usize <= MAX_PAYLOAD_BYTES {
            max_allowed
        } else {
            MAX_PAYLOAD_BYTES as u32
        };
        let res = validate_frame_header_before_alloc(&hdr, max_allowed);
        if payload_len > effective_max {
            assert!(matches!(res, Err(FrameGuardError::PayloadTooLarge { .. })));
        } else {
            assert!(res.is_ok());
            if let Ok(preview) = res {
                assert!(preview.total_frame_len == HEADER_LEN + payload_len as usize);
            }
        }
    }

    #[kani::proof]
    fn proof_resume_cursor_never_panics_and_rejects_unchanged() {
        let highest: u64 = kani::any();
        let bitmap: u64 = kani::any();
        let incoming: u64 = kani::any();
        let (decision, next_highest, next_bitmap) =
            evaluate_resume_cursor(highest, bitmap, incoming);
        match decision {
            ResumeSeqDecision::Accept => {
                assert!(incoming > 0);
                assert!(next_highest >= highest);
            }
            ResumeSeqDecision::RejectZero
            | ResumeSeqDecision::RejectDuplicate { .. }
            | ResumeSeqDecision::RejectStale { .. }
            | ResumeSeqDecision::RejectForwardJump { .. } => {
                assert_eq!(next_highest, highest);
                assert_eq!(next_bitmap, bitmap);
            }
        }
    }

    #[kani::proof]
    fn proof_frame_guard_handles_arbitrary_prefix_bytes() {
        let buf: [u8; HEADER_LEN] = kani::any();
        let max_allowed: u32 = kani::any();
        let effective_max = if max_allowed as usize <= MAX_PAYLOAD_BYTES {
            max_allowed
        } else {
            MAX_PAYLOAD_BYTES as u32
        };
        if let Ok(preview) = validate_frame_header_before_alloc(&buf, max_allowed) {
            assert_eq!(preview.magic, FRAME_MAGIC);
            assert_eq!(preview.version, PROTOCOL_VERSION);
            assert!(preview.payload_len <= effective_max);
            assert_eq!(
                preview.total_frame_len,
                HEADER_LEN + preview.payload_len as usize
            );
        }
    }
}
