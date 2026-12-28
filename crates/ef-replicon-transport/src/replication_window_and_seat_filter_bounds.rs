//! Pure-integer hidden-information seat-filter bitmask bounds (zero cross-seat
//! leakage), replication window clamping, and per-tick packet rate-cap invariants.
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum number of player seats inside a Commander pod.
pub const MAX_POD_SEAT_COUNT: usize = 4;

/// Valid 4-bit seat mask covering seats `0..4`.
pub const VALID_SEAT_MASK: u8 = (1_u8 << MAX_POD_SEAT_COUNT) - 1;

/// Minimum replication window size in snapshots/packets.
pub const MIN_REPLICATION_WINDOW: u32 = 1;

/// Maximum replication window size in snapshots/packets.
pub const MAX_REPLICATION_WINDOW: u32 = 256;

/// Default replication window size.
pub const DEFAULT_REPLICATION_WINDOW: u32 = 32;

/// Minimum allowed per-tick outbound packet rate cap.
pub const MIN_TICK_PACKET_RATE_CAP: u32 = 1;

/// Maximum allowed per-tick outbound packet rate cap.
pub const MAX_TICK_PACKET_RATE_CAP: u32 = 512;

/// Default per-tick outbound packet rate cap.
pub const DEFAULT_TICK_PACKET_RATE_CAP: u32 = 64;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const REPLICON_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by seat-filter, replication-window, and packet-rate bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepliconBoundsError {
    #[error("invalid seat index {seat_idx} (expected 0..{max_seats})")]
    InvalidSeatIndex { seat_idx: usize, max_seats: usize },
    #[error("seat filter mask 0x{mask:02x} contains reserved bits outside 0x{valid:02x}")]
    InvalidSeatMask { mask: u8, valid: u8 },
    #[error("private zone for seat {owner} leaked to unauthorized recipient mask 0x{mask:02x}")]
    CrossSeatLeak { owner: usize, mask: u8 },
}

/// Returns the single-bit mask for `seat_idx`, or `None` when out of range.
#[must_use]
pub const fn seat_bit_pure(seat_idx: usize) -> Option<u8> {
    if seat_idx >= MAX_POD_SEAT_COUNT {
        None
    } else {
        Some(1_u8 << seat_idx)
    }
}

/// Filters `requested_recipients` strictly to the owning seat's bit so opponent
/// private zones can never leak to unauthorized or reserved seat slots.
#[must_use]
pub const fn private_zone_allowed_recipients_pure(
    owner_seat_idx: usize,
    requested_recipients: u8,
) -> u8 {
    match seat_bit_pure(owner_seat_idx) {
        Some(owner_bit) => requested_recipients & owner_bit,
        None => 0,
    }
}

/// Validates fail-closed that `recipient_mask` contains only valid seat bits and
/// targets at most `owner_seat_idx` for a private zone projection.
pub const fn validate_seat_filter_mask_pure(
    owner_seat_idx: usize,
    recipient_mask: u8,
) -> Result<(), RepliconBoundsError> {
    let owner_bit = match seat_bit_pure(owner_seat_idx) {
        Some(bit) => bit,
        None => {
            return Err(RepliconBoundsError::InvalidSeatIndex {
                seat_idx: owner_seat_idx,
                max_seats: MAX_POD_SEAT_COUNT,
            });
        }
    };
    if (recipient_mask & !VALID_SEAT_MASK) != 0 {
        return Err(RepliconBoundsError::InvalidSeatMask {
            mask: recipient_mask,
            valid: VALID_SEAT_MASK,
        });
    }
    if (recipient_mask & !owner_bit) != 0 {
        return Err(RepliconBoundsError::CrossSeatLeak {
            owner: owner_seat_idx,
            mask: recipient_mask,
        });
    }
    Ok(())
}

/// Clamps replication window size strictly inside `MIN_REPLICATION_WINDOW..=MAX_REPLICATION_WINDOW`.
#[must_use]
pub const fn clamp_replication_window_pure(raw_window: u32) -> u32 {
    if raw_window < MIN_REPLICATION_WINDOW {
        MIN_REPLICATION_WINDOW
    } else if raw_window > MAX_REPLICATION_WINDOW {
        MAX_REPLICATION_WINDOW
    } else {
        raw_window
    }
}

/// Clamps per-tick packet rate cap strictly inside `MIN_TICK_PACKET_RATE_CAP..=MAX_TICK_PACKET_RATE_CAP`.
#[must_use]
pub const fn clamp_tick_packet_rate_cap_pure(raw_cap: u32) -> u32 {
    if raw_cap < MIN_TICK_PACKET_RATE_CAP {
        MIN_TICK_PACKET_RATE_CAP
    } else if raw_cap > MAX_TICK_PACKET_RATE_CAP {
        MAX_TICK_PACKET_RATE_CAP
    } else {
        raw_cap
    }
}

/// Admits up to `requested` packets in the current tick while enforcing `next_sent <= cap`.
///
/// Returns `(next_sent, admitted, throttled)` where:
/// - `admitted + throttled == requested`
/// - `sent_this_tick + admitted == next_sent`
/// - `next_sent <= cap` whenever `sent_this_tick <= cap`
#[must_use]
pub const fn admit_tick_packets_bounded_pure(
    sent_this_tick: u32,
    requested: u32,
    cap: u32,
) -> (u32, u32, u32) {
    let headroom = cap.saturating_sub(sent_this_tick);
    let admitted = if requested <= headroom {
        requested
    } else {
        headroom
    };
    let throttled = requested - admitted;
    let next_sent = sent_this_tick.saturating_add(admitted);
    (next_sent, admitted, throttled)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that private-zone seat filtering never grants access
    /// to any opponent or reserved bit, and fails closed on invalid masks/indices.
    #[kani::proof]
    fn proof_seat_filter_zero_cross_seat_leak() {
        let owner: usize = kani::any();
        let mask: u8 = kani::any();

        let allowed = private_zone_allowed_recipients_pure(owner, mask);
        if owner >= MAX_POD_SEAT_COUNT {
            assert!(allowed == 0);
            assert!(validate_seat_filter_mask_pure(owner, mask).is_err());
        } else {
            let owner_bit = 1_u8 << owner;
            assert!((allowed & !owner_bit) == 0);
            assert!((allowed & !VALID_SEAT_MASK) == 0);
            assert!(validate_seat_filter_mask_pure(owner, allowed).is_ok());
            if (mask & !VALID_SEAT_MASK) != 0 || (mask & !owner_bit) != 0 {
                assert!(validate_seat_filter_mask_pure(owner, mask).is_err());
            }
        }
    }

    /// Proves unconditionally that replication window clamping, per-tick rate-cap
    /// clamping, and packet admission preserve exact bounds and totals.
    #[kani::proof]
    fn proof_replication_window_and_tick_rate_cap_bounds() {
        let raw_window: u32 = kani::any();
        let w = clamp_replication_window_pure(raw_window);
        assert!(w >= MIN_REPLICATION_WINDOW && w <= MAX_REPLICATION_WINDOW);

        let raw_cap: u32 = kani::any();
        let c = clamp_tick_packet_rate_cap_pure(raw_cap);
        assert!(c >= MIN_TICK_PACKET_RATE_CAP && c <= MAX_TICK_PACKET_RATE_CAP);

        let sent: u32 = kani::any();
        let requested: u32 = kani::any();
        let (next_sent, admitted, throttled) = admit_tick_packets_bounded_pure(sent, requested, c);
        assert!(admitted.checked_add(throttled) == Some(requested));
        assert!(sent.checked_add(admitted) == Some(next_sent));
        if sent <= c {
            assert!(next_sent <= c);
        }
    }
}
