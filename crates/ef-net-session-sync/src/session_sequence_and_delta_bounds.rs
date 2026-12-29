//! Pure-integer monotonic session sequence progression, delta packet byte-cap
//! clamping, and exact acked/in-flight/dropped packet flow conservation.
//!
//! Zero floats, zero unordered maps, zero wall-clock calls, zero randomness,
//! `wasm32`-clean, and strictly ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum allowed non-empty delta packet size in bytes.
pub const MIN_DELTA_BYTES: u32 = 1;
/// Hard ceiling on delta packet payload size in bytes (64 KiB).
pub const MAX_DELTA_BYTES: u32 = 65_536;
/// Hard ceiling on concurrent in-flight packets per session.
pub const MAX_IN_FLIGHT_PACKETS: u32 = 256;
/// Number of unconditional Kani proof harnesses in this module.
pub const SESSION_SYNC_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors emitted by fail-closed session sync sequence and packet guards.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SessionSyncBoundsError {
    /// Incoming sequence number was stale or replayed (`received <= last`).
    #[error("stale or replayed sequence {received_seq}; last accepted was {last_seq}")]
    StaleOrReplaySequence {
        /// Last accepted sequence number.
        last_seq: u64,
        /// Rejected incoming sequence number.
        received_seq: u64,
    },
    /// Monotonic sequence counter reached `u64::MAX`.
    #[error("sequence counter exhausted at {last_seq}")]
    SequenceOverflow {
        /// Current maximum sequence number.
        last_seq: u64,
    },
    /// Delta packet payload was zero bytes.
    #[error("delta packet payload must be non-empty")]
    DeltaPacketEmpty,
    /// Delta packet payload exceeded `MAX_DELTA_BYTES`.
    #[error("delta packet size {bytes} exceeds cap {max_bytes}")]
    DeltaPacketTooLarge {
        /// Provided delta size in bytes.
        bytes: u32,
        /// Configured ceiling in bytes.
        max_bytes: u32,
    },
    /// In-flight packet window reached its configured cap.
    #[error("in-flight window full: {in_flight} >= {cap}")]
    InFlightWindowFull {
        /// Current in-flight packets.
        in_flight: u32,
        /// Configured cap.
        cap: u32,
    },
    /// Attempted to ack or drop when zero packets are in flight.
    #[error("no in-flight packets available to ack or drop")]
    NothingToAckOrDrop,
    /// Cumulative packet counter overflowed `u64`.
    #[error("packet counter overflowed u64")]
    CounterOverflow,
}

/// Pure fail-closed sequence progression check.
///
/// Returns `(next_last_seq, accepted)`:
/// - Accepts the first sequence unconditionally when `!has_seq`.
/// - Subsequently accepts strictly `received_seq > last_seq` and leaves
///   `last_seq` unchanged on stale/replay inputs.
#[must_use]
pub const fn advance_session_seq_pure(
    last_seq: u64,
    has_seq: bool,
    received_seq: u64,
) -> (u64, bool) {
    if !has_seq || received_seq > last_seq {
        (received_seq, true)
    } else {
        (last_seq, false)
    }
}

/// Overflow-safe increment for outbound session sequence numbers.
#[must_use]
pub const fn checked_next_seq_pure(last_seq: u64) -> Option<u64> {
    last_seq.checked_add(1)
}

/// Clamps any raw delta packet size into `0..=MAX_DELTA_BYTES`.
#[must_use]
pub const fn clamp_delta_bytes_pure(raw_bytes: u32) -> u32 {
    if raw_bytes > MAX_DELTA_BYTES {
        MAX_DELTA_BYTES
    } else {
        raw_bytes
    }
}

/// Checks whether `bytes` is strictly inside `MIN_DELTA_BYTES..=MAX_DELTA_BYTES`.
#[must_use]
pub const fn validate_delta_bytes_pure(bytes: u32) -> bool {
    bytes >= MIN_DELTA_BYTES && bytes <= MAX_DELTA_BYTES
}

/// Checks exact overflow-free conservation `acked + in_flight + dropped == sent`.
#[must_use]
pub const fn check_packet_flow_conservation_pure(
    acked: u64,
    in_flight: u32,
    dropped: u64,
    sent: u64,
) -> bool {
    let sum = (acked as u128) + (in_flight as u128) + (dropped as u128);
    sum == (sent as u128)
}

/// Tracks monotonic session sequence state and conserved packet flow accounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPacketFlowState {
    last_seq: u64,
    has_seq: bool,
    sent: u64,
    acked: u64,
    dropped: u64,
    in_flight: u32,
    max_in_flight: u32,
}

impl SessionPacketFlowState {
    /// Creates a fresh packet-flow tracker with `max_in_flight` clamped to `1..=MAX_IN_FLIGHT_PACKETS`.
    #[must_use]
    pub const fn new(max_in_flight: u32) -> Self {
        let cap = if max_in_flight == 0 {
            1
        } else if max_in_flight > MAX_IN_FLIGHT_PACKETS {
            MAX_IN_FLIGHT_PACKETS
        } else {
            max_in_flight
        };
        Self {
            last_seq: 0,
            has_seq: false,
            sent: 0,
            acked: 0,
            dropped: 0,
            in_flight: 0,
            max_in_flight: cap,
        }
    }

    /// Last accepted sequence number (`0` before any accepted packet).
    #[must_use]
    pub const fn last_seq(self) -> u64 {
        self.last_seq
    }

    /// Whether at least one sequence number has been accepted.
    #[must_use]
    pub const fn has_seq(self) -> bool {
        self.has_seq
    }

    /// Total accepted outbound/inbound packets recorded.
    #[must_use]
    pub const fn sent(self) -> u64 {
        self.sent
    }

    /// Total acknowledged packets.
    #[must_use]
    pub const fn acked(self) -> u64 {
        self.acked
    }

    /// Total dropped packets.
    #[must_use]
    pub const fn dropped(self) -> u64 {
        self.dropped
    }

    /// Current in-flight packets.
    #[must_use]
    pub const fn in_flight(self) -> u32 {
        self.in_flight
    }

    /// Configured in-flight window ceiling.
    #[must_use]
    pub const fn max_in_flight(self) -> u32 {
        self.max_in_flight
    }

    /// Checks `acked + in_flight + dropped == sent` and `in_flight <= max_in_flight`.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        self.in_flight <= self.max_in_flight
            && check_packet_flow_conservation_pure(
                self.acked,
                self.in_flight,
                self.dropped,
                self.sent,
            )
    }

    /// Accepts a delta packet after verifying byte bounds, strict sequence monotonicity,
    /// and in-flight window capacity.
    ///
    /// # Errors
    /// Fails closed without mutating state on empty/oversized delta, stale/replayed
    /// sequence, full window, or counter overflow.
    pub fn accept_next_seq(
        &mut self,
        seq: u64,
        delta_bytes: u32,
    ) -> Result<u64, SessionSyncBoundsError> {
        if delta_bytes == 0 {
            return Err(SessionSyncBoundsError::DeltaPacketEmpty);
        }
        if delta_bytes > MAX_DELTA_BYTES {
            return Err(SessionSyncBoundsError::DeltaPacketTooLarge {
                bytes: delta_bytes,
                max_bytes: MAX_DELTA_BYTES,
            });
        }
        let (next_seq, ok) = advance_session_seq_pure(self.last_seq, self.has_seq, seq);
        if !ok {
            return Err(SessionSyncBoundsError::StaleOrReplaySequence {
                last_seq: self.last_seq,
                received_seq: seq,
            });
        }
        if self.in_flight >= self.max_in_flight {
            return Err(SessionSyncBoundsError::InFlightWindowFull {
                in_flight: self.in_flight,
                cap: self.max_in_flight,
            });
        }
        let Some(next_sent) = self.sent.checked_add(1) else {
            return Err(SessionSyncBoundsError::CounterOverflow);
        };
        self.last_seq = next_seq;
        self.has_seq = true;
        self.sent = next_sent;
        self.in_flight += 1;
        Ok(self.last_seq)
    }

    /// Acknowledges one in-flight packet fail-closed.
    ///
    /// # Errors
    /// Returns [`SessionSyncBoundsError::NothingToAckOrDrop`] or `CounterOverflow`.
    pub fn ack_one(&mut self) -> Result<(), SessionSyncBoundsError> {
        if self.in_flight == 0 {
            return Err(SessionSyncBoundsError::NothingToAckOrDrop);
        }
        let Some(next_acked) = self.acked.checked_add(1) else {
            return Err(SessionSyncBoundsError::CounterOverflow);
        };
        self.in_flight -= 1;
        self.acked = next_acked;
        Ok(())
    }

    /// Marks one in-flight packet dropped fail-closed.
    ///
    /// # Errors
    /// Returns [`SessionSyncBoundsError::NothingToAckOrDrop`] or `CounterOverflow`.
    pub fn drop_one(&mut self) -> Result<(), SessionSyncBoundsError> {
        if self.in_flight == 0 {
            return Err(SessionSyncBoundsError::NothingToAckOrDrop);
        }
        let Some(next_dropped) = self.dropped.checked_add(1) else {
            return Err(SessionSyncBoundsError::CounterOverflow);
        };
        self.in_flight -= 1;
        self.dropped = next_dropped;
        Ok(())
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_session_sequence_strictly_monotonic_and_overflow_safe() {
        let last_seq: u64 = kani::any();
        let has_seq: bool = kani::any();
        let received_seq: u64 = kani::any();

        let (next, accepted) = advance_session_seq_pure(last_seq, has_seq, received_seq);
        if !has_seq {
            assert!(accepted && next == received_seq);
        } else if accepted {
            assert!(next == received_seq && next > last_seq);
        } else {
            assert!(next == last_seq && received_seq <= last_seq);
        }

        match checked_next_seq_pure(last_seq) {
            Some(v) => assert!(last_seq < u64::MAX && v == last_seq + 1),
            None => assert!(last_seq == u64::MAX),
        }
    }

    #[kani::proof]
    fn kani_delta_bytes_clamp_and_packet_conservation() {
        let raw_bytes: u32 = kani::any();
        assert!(clamp_delta_bytes_pure(raw_bytes) <= MAX_DELTA_BYTES);
        assert!(
            validate_delta_bytes_pure(raw_bytes)
                == (raw_bytes >= MIN_DELTA_BYTES && raw_bytes <= MAX_DELTA_BYTES)
        );

        let acked: u64 = kani::any();
        let in_flight: u32 = kani::any();
        let dropped: u64 = kani::any();
        let sent: u64 = kani::any();
        let math_sum = (acked as u128) + (in_flight as u128) + (dropped as u128);
        assert!(
            check_packet_flow_conservation_pure(acked, in_flight, dropped, sent)
                == (math_sum == (sent as u128))
        );
    }
}
