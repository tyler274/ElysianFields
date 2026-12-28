//! Bounded Commander network wire-frame validation, per-seat fog-of-war cross-seat
//! leak verification, and constant-time reconnect token comparison.
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use ef_mtg_politics::RedactedZoneView;
use ef_mtg_rules::PlayerId;
use ef_roguelike_pvpve::RedactedAllegianceView;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::protocol::SeatPrivateSnapshot;

/// Maximum permitted serialized wire-frame payload size (64 KiB).
pub const MAX_COMMANDER_WIRE_FRAME_BYTES: usize = 64 * 1024;

/// Maximum seat count inside a Commander pod.
pub const MAX_POD_SEATS: usize = 4;

/// Exact byte length of a reconnect authentication token (256-bit).
pub const RECONNECT_TOKEN_LEN: usize = 32;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const NET_COMMANDER_WIRE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by wire-frame, FoW redaction, and reconnect token guards.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireFrameBoundsError {
    #[error("wire frame is empty")]
    EmptyFrame,
    #[error("wire frame exceeds maximum size ({len} > {max} bytes)")]
    FrameTooLarge { len: usize, max: usize },
    #[error("wire sequence {next_seq} is not strictly greater than previous {prev_seq}")]
    NonMonotonicSequence { prev_seq: u64, next_seq: u64 },
    #[error("invalid pod seat index {seat_idx} (expected 0..{max_seats})")]
    InvalidSeatIndex { seat_idx: usize, max_seats: usize },
    #[error("snapshot wrapper viewer ({wrapper}) does not match inner viewer ({inner})")]
    ViewerMismatch { wrapper: u32, inner: u32 },
    #[error("cross-seat hand leak detected for viewer {viewer} seeing seat {leaked_seat}")]
    CrossSeatHandLeak { viewer: u32, leaked_seat: u32 },
    #[error(
        "cross-seat covert allegiance leak detected for viewer {viewer} seeing seat {leaked_seat}"
    )]
    CrossSeatCovertLeak { viewer: u32, leaked_seat: u32 },
    #[error("library contents leaked for seat {leaked_seat} (must remain hidden count)")]
    LibraryLeak { leaked_seat: u32 },
    #[error("invalid reconnect token length {len} (expected {expected})")]
    InvalidTokenLength { len: usize, expected: usize },
    #[error("reconnect token mismatch")]
    TokenMismatch,
}

/// Pure scalar wire-frame size and strict monotonic sequence predicate.
#[must_use]
pub const fn check_wire_frame_pure(frame_len: usize, prev_seq: u64, next_seq: u64) -> bool {
    frame_len > 0 && frame_len <= MAX_COMMANDER_WIRE_FRAME_BYTES && next_seq > prev_seq
}

/// Validates wire-frame byte cap and strict monotonic sequence progression.
pub const fn validate_wire_frame_pure(
    frame_len: usize,
    prev_seq: u64,
    next_seq: u64,
) -> Result<(), WireFrameBoundsError> {
    if frame_len == 0 {
        return Err(WireFrameBoundsError::EmptyFrame);
    }
    if frame_len > MAX_COMMANDER_WIRE_FRAME_BYTES {
        return Err(WireFrameBoundsError::FrameTooLarge {
            len: frame_len,
            max: MAX_COMMANDER_WIRE_FRAME_BYTES,
        });
    }
    if next_seq <= prev_seq {
        return Err(WireFrameBoundsError::NonMonotonicSequence { prev_seq, next_seq });
    }
    Ok(())
}

/// Per-seat monotonic sequence tracker for a 4-seat Commander pod.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireSequenceTracker {
    last_seq_by_seat: [u64; MAX_POD_SEATS],
}

impl WireSequenceTracker {
    /// Creates a new tracker expecting initial sequence numbers `>= 1`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            last_seq_by_seat: [0; MAX_POD_SEATS],
        }
    }

    /// Returns the last accepted sequence number for `seat_idx`.
    pub const fn last_seq(&self, seat_idx: usize) -> Result<u64, WireFrameBoundsError> {
        if seat_idx >= MAX_POD_SEATS {
            return Err(WireFrameBoundsError::InvalidSeatIndex {
                seat_idx,
                max_seats: MAX_POD_SEATS,
            });
        }
        Ok(self.last_seq_by_seat[seat_idx])
    }

    /// Validates frame size and strictly advances the sequence watermark for `seat_idx`.
    pub fn validate_and_advance(
        &mut self,
        seat_idx: usize,
        frame_len: usize,
        next_seq: u64,
    ) -> Result<(), WireFrameBoundsError> {
        if seat_idx >= MAX_POD_SEATS {
            return Err(WireFrameBoundsError::InvalidSeatIndex {
                seat_idx,
                max_seats: MAX_POD_SEATS,
            });
        }
        let prev_seq = self.last_seq_by_seat[seat_idx];
        validate_wire_frame_pure(frame_len, prev_seq, next_seq)?;
        self.last_seq_by_seat[seat_idx] = next_seq;
        Ok(())
    }
}

/// Checks whether a player's zone pair preserves fog-of-war invariants for `viewer`.
#[must_use]
pub const fn is_zone_visibility_safe(
    viewer: PlayerId,
    subject: PlayerId,
    hand_is_public: bool,
    library_is_public: bool,
) -> bool {
    if library_is_public {
        return false;
    }
    if subject.0 != viewer.0 && hand_is_public {
        return false;
    }
    true
}

/// Verifies that a [`SeatPrivateSnapshot`] has zero cross-seat hand or library leaks
/// and consistent viewer identity across MTG and optional PvPvE projections.
pub fn verify_snapshot_zero_cross_seat_leak(
    snapshot: &SeatPrivateSnapshot,
) -> Result<(), WireFrameBoundsError> {
    if snapshot.viewer != snapshot.mtg_view.viewer {
        return Err(WireFrameBoundsError::ViewerMismatch {
            wrapper: snapshot.viewer.0,
            inner: snapshot.mtg_view.viewer.0,
        });
    }
    if let Some(pvpve) = &snapshot.pvpve_view {
        if pvpve.viewer != snapshot.viewer {
            return Err(WireFrameBoundsError::ViewerMismatch {
                wrapper: snapshot.viewer.0,
                inner: pvpve.viewer.0,
            });
        }
        for (&seat, allegiance) in &pvpve.seats {
            if seat != snapshot.viewer
                && matches!(allegiance, RedactedAllegianceView::SelfCovertRaccoon { .. })
            {
                return Err(WireFrameBoundsError::CrossSeatCovertLeak {
                    viewer: snapshot.viewer.0,
                    leaked_seat: seat.0,
                });
            }
        }
    }

    for player_view in &snapshot.mtg_view.players {
        let hand_is_public = matches!(player_view.hand, RedactedZoneView::Public(_));
        let library_is_public = matches!(player_view.library, RedactedZoneView::Public(_));
        if library_is_public {
            return Err(WireFrameBoundsError::LibraryLeak {
                leaked_seat: player_view.player.0,
            });
        }
        if !is_zone_visibility_safe(
            snapshot.viewer,
            player_view.player,
            hand_is_public,
            library_is_public,
        ) {
            return Err(WireFrameBoundsError::CrossSeatHandLeak {
                viewer: snapshot.viewer.0,
                leaked_seat: player_view.player.0,
            });
        }
    }

    Ok(())
}

/// Branchless constant-time equality check over fixed 32-byte reconnect tokens.
#[must_use]
pub const fn constant_time_token_eq_32_pure(
    expected: &[u8; RECONNECT_TOKEN_LEN],
    candidate: &[u8; RECONNECT_TOKEN_LEN],
) -> bool {
    let mut diff: u8 = 0;
    let mut i: usize = 0;
    while i < RECONNECT_TOKEN_LEN {
        diff |= expected[i] ^ candidate[i];
        i += 1;
    }
    diff == 0
}

/// Constant-time comparison over variable-length slices enforcing exact 32-byte length.
#[must_use]
pub fn constant_time_token_eq_pure(expected: &[u8], candidate: &[u8]) -> bool {
    if expected.len() != RECONNECT_TOKEN_LEN || candidate.len() != RECONNECT_TOKEN_LEN {
        return false;
    }
    let mut diff: u8 = 0;
    for (&lhs, &rhs) in expected.iter().zip(candidate.iter()) {
        diff |= lhs ^ rhs;
    }
    diff == 0
}

/// Validates reconnect token length (`32` bytes) and verifies equality in constant time.
pub fn verify_reconnect_token(
    expected: &[u8],
    candidate: &[u8],
) -> Result<(), WireFrameBoundsError> {
    if expected.len() != RECONNECT_TOKEN_LEN {
        return Err(WireFrameBoundsError::InvalidTokenLength {
            len: expected.len(),
            expected: RECONNECT_TOKEN_LEN,
        });
    }
    if candidate.len() != RECONNECT_TOKEN_LEN {
        return Err(WireFrameBoundsError::InvalidTokenLength {
            len: candidate.len(),
            expected: RECONNECT_TOKEN_LEN,
        });
    }
    if !constant_time_token_eq_pure(expected, candidate) {
        return Err(WireFrameBoundsError::TokenMismatch);
    }
    Ok(())
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that `check_wire_frame_pure` enforces exact byte-cap
    /// and strict monotonic sequence progression across all integer inputs.
    #[kani::proof]
    fn proof_wire_frame_cap_and_strict_monotonic_seq() {
        let len: usize = kani::any();
        let prev_seq: u64 = kani::any();
        let next_seq: u64 = kani::any();
        let ok = check_wire_frame_pure(len, prev_seq, next_seq);
        let expected = len > 0 && len <= MAX_COMMANDER_WIRE_FRAME_BYTES && next_seq > prev_seq;
        assert!(ok == expected);
    }

    /// Proves unconditionally that `constant_time_token_eq_32_pure` returns `true`
    /// if and only if both 32-byte tokens are byte-for-byte identical.
    #[kani::proof]
    fn proof_constant_time_token_eq_exact() {
        let expected: [u8; RECONNECT_TOKEN_LEN] = kani::any();
        let candidate: [u8; RECONNECT_TOKEN_LEN] = kani::any();
        let eq = constant_time_token_eq_32_pure(&expected, &candidate);
        assert!(eq == (expected == candidate));
    }
}
