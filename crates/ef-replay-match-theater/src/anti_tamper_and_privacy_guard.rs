#![forbid(unsafe_code)]
//! Replay match theater playback cursor bounds, constant-time anti-tamper archive
//! digest verification, and hidden-info / closed-decklist projection guard reusing
//! [`PerspectiveMode`].
//!
//! Pure-Rust, deterministic, `serde`-serializable, `wasm32`-clean, and zero-Bevy.

use ef_commander_live_session::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::perspective::PerspectiveMode;

/// Fixed magic prefix identifying a signed match theater envelope.
pub const THEATER_ARCHIVE_MAGIC: [u8; 4] = *b"EFMT";
/// Supported signed match theater envelope version.
pub const THEATER_ARCHIVE_VERSION: u16 = 1;
/// Fixed little-endian header length in bytes.
///
/// Layout:
/// - `[0..4]`: magic (`"EFMT"`)
/// - `[4..6]`: version (`u16`)
/// - `[6..8]`: flags (`u16`)
/// - `[8..16]`: payload length (`u64`)
/// - `[16..24]`: canonical FNV-1a 64-bit digest (`u64`) over `[0..16] || payload`
pub const THEATER_HEADER_LEN: usize = 24;

/// Errors emitted by playback cursor validation and anti-tamper digest verification.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TheaterGuardError {
    /// Timeline contained zero frames.
    #[error("replay timeline must contain at least one frame")]
    EmptyTimeline,
    /// Timeline tick and sequence arrays had differing lengths.
    #[error("replay timeline length mismatch: ticks={ticks}, seqs={seqs}")]
    TimelineLengthMismatch {
        /// Number of tick entries supplied.
        ticks: usize,
        /// Number of sequence entries supplied.
        seqs: usize,
    },
    /// Tick regressed below the preceding frame tick.
    #[error("non-monotonic replay tick: prev={prev_tick}, got={got_tick}")]
    NonMonotonicTick {
        /// Previous frame tick.
        prev_tick: u64,
        /// Regressing frame tick.
        got_tick: u64,
    },
    /// Sequence number duplicated or regressed below the preceding frame sequence.
    #[error("non-increasing replay seq: prev={prev_seq}, got={got_seq}")]
    NonIncreasingSeq {
        /// Previous frame sequence.
        prev_seq: u64,
        /// Invalid incoming frame sequence.
        got_seq: u64,
    },
    /// Seek target fell outside `0..frame_count`.
    #[error("seek index {target_idx} out of bounds for frame_count={frame_count}")]
    SeekOutOfBounds {
        /// Requested frame index.
        target_idx: usize,
        /// Total valid frames in the timeline.
        frame_count: usize,
    },
    /// Signed archive byte buffer was shorter than [`THEATER_HEADER_LEN`].
    #[error("truncated theater archive header: got {actual_len} bytes, need {min_len}")]
    TruncatedHeader {
        /// Observed byte length.
        actual_len: usize,
        /// Required header byte length.
        min_len: usize,
    },
    /// Header magic bytes did not match [`THEATER_ARCHIVE_MAGIC`].
    #[error("invalid theater archive magic bytes")]
    BadHeaderMagic,
    /// Header schema version is unsupported.
    #[error("unsupported theater archive version: expected {expected}, got {got}")]
    UnsupportedVersion {
        /// Expected version number.
        expected: u16,
        /// Declared version number.
        got: u16,
    },
    /// Declared payload length did not match trailing byte count.
    #[error("theater payload length mismatch: header={header_len}, actual={actual_len}")]
    PayloadLengthMismatch {
        /// Byte count declared in header.
        header_len: u64,
        /// Actual trailing byte count.
        actual_len: usize,
    },
    /// Constant-time digest verification failed (tampered or corrupted payload).
    ///
    /// Deliberately avoids echoing expected digest bytes.
    #[error("theater archive digest verification failed")]
    DigestMismatch,
}

/// Pure seek index validator shared between runtime code and Kani proofs.
///
/// Returns `Some(target_idx)` strictly when `frame_count > 0 && target_idx < frame_count`.
#[must_use]
pub const fn resolve_seek_index(target_idx: usize, frame_count: usize) -> Option<usize> {
    if frame_count == 0 || target_idx >= frame_count {
        None
    } else {
        Some(target_idx)
    }
}

/// Pure overflow-safe scrub/rewind index calculator shared between runtime and Kani proofs.
///
/// Computes `current_idx + delta` in `i128` and clamps into `0..frame_count`.
/// Returns `None` when `frame_count == 0`.
#[must_use]
pub const fn clamp_scrub_index(
    delta: i64,
    current_idx: usize,
    frame_count: usize,
) -> Option<usize> {
    if frame_count == 0 {
        return None;
    }
    let max_idx = (frame_count - 1) as i128;
    let cur = current_idx as i128;
    let clamped_cur = if cur > max_idx { max_idx } else { cur };
    let next = clamped_cur.saturating_add(delta as i128);
    if next <= 0 {
        Some(0)
    } else if next >= max_idx {
        Some(frame_count - 1)
    } else {
        Some(next as usize)
    }
}

/// Constant-time 64-bit integer equality check using branchless XOR folding.
#[must_use]
pub const fn constant_time_eq_u64(a: u64, b: u64) -> bool {
    let diff = a ^ b;
    let mut folded = diff | (diff >> 32);
    folded |= folded >> 16;
    folded |= folded >> 8;
    folded |= folded >> 4;
    folded |= folded >> 2;
    folded |= folded >> 1;
    (folded & 1) == 0
}

/// Constant-time byte-slice equality check (fails closed on length mismatch).
#[must_use]
pub fn constant_time_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&lhs, &rhs) in a.iter().zip(b.iter()) {
        diff |= lhs ^ rhs;
    }
    diff == 0
}

/// Encodes a signed match theater envelope with canonical FNV-1a 64-bit digest.
///
/// Reuses `ef_commander_live_session::fnv1a_64` with zero local hash helpers.
#[must_use]
pub fn encode_signed_theater_payload(flags: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(THEATER_HEADER_LEN.saturating_add(payload.len()));
    out.extend_from_slice(&THEATER_ARCHIVE_MAGIC);
    out.extend_from_slice(&THEATER_ARCHIVE_VERSION.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    let mut digest_input = Vec::with_capacity(16usize.saturating_add(payload.len()));
    digest_input.extend_from_slice(&out[..16]);
    digest_input.extend_from_slice(payload);
    let digest = fnv1a_64(&digest_input);
    out.extend_from_slice(&digest.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// Verifies a signed match theater envelope in constant time, returning `(flags, payload)`.
///
/// Fails closed on truncated header, invalid magic, unsupported version, length mismatch,
/// or tampered digest/body bytes.
pub fn verify_signed_theater_payload(bytes: &[u8]) -> Result<(u16, &[u8]), TheaterGuardError> {
    if bytes.len() < THEATER_HEADER_LEN {
        return Err(TheaterGuardError::TruncatedHeader {
            actual_len: bytes.len(),
            min_len: THEATER_HEADER_LEN,
        });
    }
    let magic = &bytes[0..4];
    if !constant_time_eq_bytes(magic, &THEATER_ARCHIVE_MAGIC) {
        return Err(TheaterGuardError::BadHeaderMagic);
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version != THEATER_ARCHIVE_VERSION {
        return Err(TheaterGuardError::UnsupportedVersion {
            expected: THEATER_ARCHIVE_VERSION,
            got: version,
        });
    }
    let flags = u16::from_le_bytes([bytes[6], bytes[7]]);
    let declared_len = u64::from_le_bytes([
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
    ]);
    let payload = &bytes[THEATER_HEADER_LEN..];
    if declared_len != payload.len() as u64 {
        return Err(TheaterGuardError::PayloadLengthMismatch {
            header_len: declared_len,
            actual_len: payload.len(),
        });
    }
    let expected_digest = &bytes[16..24];
    let mut digest_input = Vec::with_capacity(16usize.saturating_add(payload.len()));
    digest_input.extend_from_slice(&bytes[0..16]);
    digest_input.extend_from_slice(payload);
    let actual_digest_bytes = fnv1a_64(&digest_input).to_le_bytes();
    if !constant_time_eq_bytes(expected_digest, &actual_digest_bytes) {
        return Err(TheaterGuardError::DigestMismatch);
    }
    Ok((flags, payload))
}

/// Bounds-checked replay playback cursor enforcing monotonic ticks and strict sequences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackCursor {
    ticks: Vec<u64>,
    seqs: Vec<u64>,
    current_idx: usize,
}

impl PlaybackCursor {
    /// Validates non-empty timeline, non-decreasing ticks, and strictly increasing sequences.
    pub fn new(ticks: Vec<u64>, seqs: Vec<u64>) -> Result<Self, TheaterGuardError> {
        if ticks.is_empty() {
            return Err(TheaterGuardError::EmptyTimeline);
        }
        if ticks.len() != seqs.len() {
            return Err(TheaterGuardError::TimelineLengthMismatch {
                ticks: ticks.len(),
                seqs: seqs.len(),
            });
        }
        for i in 1..ticks.len() {
            if ticks[i] < ticks[i - 1] {
                return Err(TheaterGuardError::NonMonotonicTick {
                    prev_tick: ticks[i - 1],
                    got_tick: ticks[i],
                });
            }
            if seqs[i] <= seqs[i - 1] {
                return Err(TheaterGuardError::NonIncreasingSeq {
                    prev_seq: seqs[i - 1],
                    got_seq: seqs[i],
                });
            }
        }
        Ok(Self {
            ticks,
            seqs,
            current_idx: 0,
        })
    }

    /// Total frames in the validated timeline.
    #[must_use]
    pub const fn frame_count(&self) -> usize {
        self.ticks.len()
    }

    /// Current zero-based playback frame index.
    #[must_use]
    pub const fn current_idx(&self) -> usize {
        self.current_idx
    }

    /// Current frame tick timestamp (`0` if deserialized state is out of bounds).
    #[must_use]
    pub fn current_tick(&self) -> u64 {
        self.ticks.get(self.current_idx).copied().unwrap_or(0)
    }

    /// Current frame sequence number (`0` if deserialized state is out of bounds).
    #[must_use]
    pub fn current_seq(&self) -> u64 {
        self.seqs.get(self.current_idx).copied().unwrap_or(0)
    }

    /// Seeks strictly to `target_idx`, rejecting out-of-bounds indices without mutating state.
    pub fn seek(&mut self, target_idx: usize) -> Result<usize, TheaterGuardError> {
        let Some(valid) = resolve_seek_index(target_idx, self.ticks.len()) else {
            return Err(TheaterGuardError::SeekOutOfBounds {
                target_idx,
                frame_count: self.ticks.len(),
            });
        };
        self.current_idx = valid;
        Ok(valid)
    }

    /// Advances forward by one frame if not already at the final frame.
    pub fn step_forward(&mut self) -> Result<usize, TheaterGuardError> {
        let next = self.current_idx.saturating_add(1);
        self.seek(next)
    }

    /// Safely scrubs forward or backward by `delta`, clamped to `0..frame_count`.
    pub fn scrub(&mut self, delta: i64) -> usize {
        let next = clamp_scrub_index(delta, self.current_idx, self.ticks.len()).unwrap_or(0);
        self.current_idx = next;
        next
    }

    /// Safely rewinds backward by `steps`, saturating at frame `0`.
    pub fn rewind(&mut self, steps: usize) -> usize {
        self.current_idx = self.current_idx.saturating_sub(steps);
        self.current_idx
    }
}

/// Authoritative seat record for guarded match theater projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TheaterSeatRecord {
    /// Zero-based seat index.
    pub seat: u8,
    /// Public commander card names.
    pub public_commanders: Vec<String>,
    /// Public graveyard card names.
    pub public_graveyard: Vec<String>,
    /// Private hand card names.
    pub hand: Vec<String>,
    /// Private library card names in top-to-bottom order.
    pub library: Vec<String>,
    /// Whether this seat registered a closed (private) decklist.
    pub decklist_closed: bool,
    /// Full registered decklist card names.
    pub decklist: Vec<String>,
}

/// Redacted seat projection safe for the requested [`PerspectiveMode`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardedTheaterSeatView {
    /// Zero-based seat index.
    pub seat: u8,
    /// Perspective mode applied (reuses [`PerspectiveMode`]).
    pub perspective: PerspectiveMode,
    /// Public commander card names.
    pub public_commanders: Vec<String>,
    /// Public graveyard card names.
    pub public_graveyard: Vec<String>,
    /// Public opaque hand card count.
    pub hand_count: usize,
    /// Public opaque library card count.
    pub library_count: usize,
    /// Public opaque decklist size.
    pub decklist_size: usize,
    /// Whether this seat's decklist is closed.
    pub decklist_closed: bool,
    /// Visible hand cards (`None` for spectators and non-owner seats).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_hand: Option<Vec<String>>,
    /// Visible library cards (`None` unless `PerspectiveMode::Omniscient`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_library: Option<Vec<String>>,
    /// Visible decklist cards (`None` for spectators/opponents when closed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_decklist: Option<Vec<String>>,
}

impl GuardedTheaterSeatView {
    /// Returns `true` if `card_name` appears in any revealed private field.
    #[must_use]
    pub fn exposes_private_card(&self, card_name: &str) -> bool {
        self.visible_hand
            .as_ref()
            .is_some_and(|cards| cards.iter().any(|c| c == card_name))
            || self
                .visible_library
                .as_ref()
                .is_some_and(|cards| cards.iter().any(|c| c == card_name))
            || self
                .visible_decklist
                .as_ref()
                .is_some_and(|cards| cards.iter().any(|c| c == card_name))
    }
}

/// Pure exposure matrix reusing [`PerspectiveMode`] (zero duplicate visibility enums).
///
/// Returns `(expose_hand, expose_library, expose_decklist)`.
#[must_use]
pub const fn theater_perspective_exposure(
    perspective: PerspectiveMode,
    owner_seat: u8,
    decklist_closed: bool,
) -> (bool, bool, bool) {
    match perspective {
        PerspectiveMode::SpectatorPublic => (false, false, !decklist_closed),
        PerspectiveMode::Seat(viewer_seat) => {
            if viewer_seat == owner_seat {
                (true, false, true)
            } else {
                (false, false, !decklist_closed)
            }
        }
        PerspectiveMode::Omniscient => (true, true, true),
    }
}

/// Projects a [`TheaterSeatRecord`] according to [`PerspectiveMode`].
#[must_use]
pub fn project_guarded_theater_seat(
    record: &TheaterSeatRecord,
    perspective: PerspectiveMode,
) -> GuardedTheaterSeatView {
    let (expose_hand, expose_library, expose_decklist) =
        theater_perspective_exposure(perspective, record.seat, record.decklist_closed);
    GuardedTheaterSeatView {
        seat: record.seat,
        perspective,
        public_commanders: record.public_commanders.clone(),
        public_graveyard: record.public_graveyard.clone(),
        hand_count: record.hand.len(),
        library_count: record.library.len(),
        decklist_size: record.decklist.len(),
        decklist_closed: record.decklist_closed,
        visible_hand: expose_hand.then(|| record.hand.clone()),
        visible_library: expose_library.then(|| record.library.clone()),
        visible_decklist: expose_decklist.then(|| record.decklist.clone()),
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves seek and overflow-safe scrub indices always stay strictly within `0..frame_count`
    /// and fail closed (`None`) on empty timelines. Unconditional proof (zero escapes).
    #[kani::proof]
    fn prove_seek_and_scrub_bounds_safe() {
        let target_idx: usize = kani::any();
        let current_idx: usize = kani::any();
        let delta: i64 = kani::any();
        let frame_count: usize = kani::any();

        let seek = resolve_seek_index(target_idx, frame_count);
        match seek {
            Some(idx) => {
                assert!(frame_count > 0);
                assert!(idx < frame_count);
                assert!(idx == target_idx);
            }
            None => {
                assert!(frame_count == 0 || target_idx >= frame_count);
            }
        }

        let scrubbed = clamp_scrub_index(delta, current_idx, frame_count);
        match scrubbed {
            Some(idx) => {
                assert!(frame_count > 0);
                assert!(idx < frame_count);
            }
            None => {
                assert!(frame_count == 0);
            }
        }
    }

    /// Proves strict perspective isolation for hidden hands, libraries, and closed decklists,
    /// and proves `constant_time_eq_u64(a, b) == (a == b)` for all symbolic `u64` pairs.
    /// Unconditional proof (zero escapes).
    #[kani::proof]
    fn prove_theater_perspective_isolation_and_ct_eq() {
        let mode_sel: u8 = kani::any();
        let viewer_seat: u8 = kani::any();
        let owner_seat: u8 = kani::any();
        let decklist_closed: bool = kani::any();

        let perspective = match mode_sel % 3 {
            0 => PerspectiveMode::SpectatorPublic,
            1 => PerspectiveMode::Seat(viewer_seat),
            _ => PerspectiveMode::Omniscient,
        };

        let (hand, library, decklist) =
            theater_perspective_exposure(perspective, owner_seat, decklist_closed);

        match perspective {
            PerspectiveMode::SpectatorPublic => {
                assert!(!hand);
                assert!(!library);
                assert!(decklist == !decklist_closed);
            }
            PerspectiveMode::Seat(s) if s == owner_seat => {
                assert!(hand);
                assert!(!library);
                assert!(decklist);
            }
            PerspectiveMode::Seat(_) => {
                assert!(!hand);
                assert!(!library);
                assert!(decklist == !decklist_closed);
            }
            PerspectiveMode::Omniscient => {
                assert!(hand && library && decklist);
            }
        }

        let a: u64 = kani::any();
        let b: u64 = kani::any();
        assert!(constant_time_eq_u64(a, b) == (a == b));
    }
}
