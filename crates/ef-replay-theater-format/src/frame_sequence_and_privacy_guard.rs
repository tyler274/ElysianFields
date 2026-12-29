//! Replay frame-sequence strict monotonicity, non-decreasing timestamp bounds,
//! closed-decklist / hidden-hand replay redaction reusing [`ReplayViewScope`],
//! and Book 1-4B commentary spoiler firewall scrub parity via `ef_core::spoiler_norm`.
//!
//! Pure-Rust, deterministic, `serde`-serializable, `wasm32`-clean, and zero-Bevy.

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use ef_core::spoiler_norm::{
    SPOILER_BOOK_5A_INDEX, contains_gated_spoiler, is_book_spoiler_gated, scrub_gated_spoiler,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::redaction::ReplayViewScope;

/// Default maximum frame count permitted in a single guarded replay stream.
pub const DEFAULT_MAX_REPLAY_FRAMES: usize = 65_536;

/// Pure verdict returned by [`check_frame_step`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameStepVerdict {
    /// Frame satisfies bounds, strict sequence monotonicity, and non-decreasing timestamp.
    Accepted,
    /// Configured `max_frames` limit was zero.
    InvalidLimit,
    /// Stream already reached `max_frames`.
    FrameLimitExceeded,
    /// Incoming `frame_seq` duplicated or regressed below `prev_seq`.
    NonIncreasingSeq,
    /// Incoming `timestamp_ms` moved backward relative to `prev_ts_ms`.
    BackwardTimestamp,
}

/// Action taken when replay commentary trips the Book 1-4B spoiler firewall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentarySpoilerMode {
    /// Replace gated spoiler commentary with `ef_core::spoiler_norm::SPOILER_SCRUB_MARKER`.
    #[default]
    Scrub,
    /// Reject the frame with [`FrameGuardError::SpoilerBlocked`].
    Block,
}

/// Errors emitted by [`ReplayFrameGuard`] and closed-decklist replay projection.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FrameGuardError {
    /// Guard was configured with `max_frames == 0`.
    #[error("replay frame guard max_frames must be >= 1")]
    InvalidMaxFrames,
    /// Stream exceeded configured maximum frame count.
    #[error("replay frame count exceeded max_frames={max_frames} (attempted={attempted})")]
    FrameCountExceeded {
        /// Frame count attempted (`accepted_count + 1`).
        attempted: usize,
        /// Configured hard ceiling.
        max_frames: usize,
    },
    /// Frame sequence duplicated or regressed below the prior accepted frame.
    #[error("non-increasing replay frame_seq: prev={prev_seq}, got={got_seq}")]
    NonIncreasingFrameSeq {
        /// Previously accepted sequence number.
        prev_seq: u64,
        /// Incoming sequence number.
        got_seq: u64,
    },
    /// Frame timestamp moved backward relative to the prior accepted frame.
    #[error("backward replay timestamp_ms: prev={prev_ts_ms}, got={got_ts_ms}")]
    BackwardTimestamp {
        /// Previously accepted timestamp in milliseconds.
        prev_ts_ms: u64,
        /// Incoming timestamp in milliseconds.
        got_ts_ms: u64,
    },
    /// Replay commentary triggered the Book 1-4B spoiler firewall under `Block` mode.
    ///
    /// Deliberately avoids echoing the gated term.
    #[error("replay commentary blocked by spoiler firewall (book_index={book_index})")]
    SpoilerBlocked {
        /// Active campaign book index (`0..=4`).
        book_index: u8,
    },
    /// Post-game judge projection was requested before `match_finished == true`.
    #[error("post_game_judge replay projection denied before match_finished == true")]
    JudgeViewBeforeMatchEnd,
}

/// Raw replay frame submitted to [`ReplayFrameGuard::push_frame`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayFrameEnvelope {
    /// Strictly increasing sequence number.
    pub frame_seq: u64,
    /// Non-decreasing timestamp in integer milliseconds.
    pub timestamp_ms: u64,
    /// Active pod seat index for this frame.
    pub active_seat: u8,
    /// Optional commentary annotation attached to this frame.
    pub commentary: Option<String>,
}

/// Guard-validated replay frame with sanitized commentary and running FNV-1a digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidatedReplayFrame {
    /// Verified strictly increasing frame sequence number.
    pub frame_seq: u64,
    /// Verified non-decreasing timestamp in milliseconds.
    pub timestamp_ms: u64,
    /// Active pod seat index.
    pub active_seat: u8,
    /// Sanitized commentary text (`None` when absent).
    pub commentary: Option<String>,
    /// `true` if `Scrub` mode replaced gated Book 1-4B spoiler commentary.
    pub commentary_scrubbed: bool,
    /// Running 16-char lowercase hex FNV-1a 64-bit stream digest.
    pub stream_digest_hex: String,
}

/// Pure frame-ordering and bound predicate shared between runtime checks and Kani proofs.
#[must_use]
pub const fn check_frame_step(
    has_prev: bool,
    prev_seq: u64,
    prev_ts_ms: u64,
    next_seq: u64,
    next_ts_ms: u64,
    count_so_far: usize,
    max_frames: usize,
) -> FrameStepVerdict {
    if max_frames == 0 {
        return FrameStepVerdict::InvalidLimit;
    }
    if count_so_far >= max_frames {
        return FrameStepVerdict::FrameLimitExceeded;
    }
    if has_prev && next_seq <= prev_seq {
        return FrameStepVerdict::NonIncreasingSeq;
    }
    if has_prev && next_ts_ms < prev_ts_ms {
        return FrameStepVerdict::BackwardTimestamp;
    }
    FrameStepVerdict::Accepted
}

/// Sanitizes replay commentary text against the Book 1-4B Spoiler Firewall
/// reusing `ef_core::spoiler_norm`.
pub fn sanitize_replay_commentary(
    text: &str,
    book_index: u8,
    mode: CommentarySpoilerMode,
) -> Result<(String, bool), FrameGuardError> {
    if !is_book_spoiler_gated(book_index) {
        return Ok((text.to_owned(), false));
    }
    match mode {
        CommentarySpoilerMode::Block => {
            if contains_gated_spoiler(text, book_index) {
                Err(FrameGuardError::SpoilerBlocked { book_index })
            } else {
                Ok((text.to_owned(), false))
            }
        }
        CommentarySpoilerMode::Scrub => Ok(scrub_gated_spoiler(text, book_index)),
    }
}

/// Stateful replay frame-sequence monotonicity, timestamp, count-bound, and commentary guard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayFrameGuard {
    max_frames: usize,
    active_book_index: u8,
    spoiler_mode: CommentarySpoilerMode,
    has_prev: bool,
    prev_seq: u64,
    prev_ts_ms: u64,
    accepted_count: usize,
    scrubbed_commentary_count: u32,
    running_hash: u64,
}

impl ReplayFrameGuard {
    /// Creates a new frame guard enforcing `max_frames >= 1` and Book 1-4B spoiler rules.
    pub fn new(
        max_frames: usize,
        active_book_index: u8,
        spoiler_mode: CommentarySpoilerMode,
    ) -> Result<Self, FrameGuardError> {
        if max_frames == 0 {
            return Err(FrameGuardError::InvalidMaxFrames);
        }
        Ok(Self {
            max_frames,
            active_book_index,
            spoiler_mode,
            has_prev: false,
            prev_seq: 0,
            prev_ts_ms: 0,
            accepted_count: 0,
            scrubbed_commentary_count: 0,
            running_hash: FNV1A_OFFSET_BASIS_64,
        })
    }

    /// Canonical Book 5A reveal threshold (`>= 5` unlocks gated v4.x commentary).
    pub const BOOK_5A_UNLOCK_INDEX: u8 = SPOILER_BOOK_5A_INDEX;

    /// Returns the number of accepted frames.
    #[must_use]
    pub const fn accepted_count(&self) -> usize {
        self.accepted_count
    }

    /// Returns the number of commentary annotations scrubbed by the spoiler firewall.
    #[must_use]
    pub const fn scrubbed_commentary_count(&self) -> u32 {
        self.scrubbed_commentary_count
    }

    /// Returns the current 16-char lowercase hex FNV-1a 64-bit digest.
    #[must_use]
    pub fn stream_digest_hex(&self) -> String {
        format!("{:016x}", self.running_hash)
    }

    /// Validates and appends a replay frame.
    ///
    /// Ordering, bound, and spoiler checks execute before mutating guard state, so
    /// rejected frames never advance `prev_seq`, `prev_ts_ms`, or `accepted_count`.
    pub fn push_frame(
        &mut self,
        frame: &ReplayFrameEnvelope,
    ) -> Result<ValidatedReplayFrame, FrameGuardError> {
        match check_frame_step(
            self.has_prev,
            self.prev_seq,
            self.prev_ts_ms,
            frame.frame_seq,
            frame.timestamp_ms,
            self.accepted_count,
            self.max_frames,
        ) {
            FrameStepVerdict::Accepted => {}
            FrameStepVerdict::InvalidLimit => return Err(FrameGuardError::InvalidMaxFrames),
            FrameStepVerdict::FrameLimitExceeded => {
                return Err(FrameGuardError::FrameCountExceeded {
                    attempted: self.accepted_count.saturating_add(1),
                    max_frames: self.max_frames,
                });
            }
            FrameStepVerdict::NonIncreasingSeq => {
                return Err(FrameGuardError::NonIncreasingFrameSeq {
                    prev_seq: self.prev_seq,
                    got_seq: frame.frame_seq,
                });
            }
            FrameStepVerdict::BackwardTimestamp => {
                return Err(FrameGuardError::BackwardTimestamp {
                    prev_ts_ms: self.prev_ts_ms,
                    got_ts_ms: frame.timestamp_ms,
                });
            }
        }

        let (commentary, commentary_scrubbed) = match frame.commentary.as_deref() {
            Some(raw) => {
                let (sanitized, hit) =
                    sanitize_replay_commentary(raw, self.active_book_index, self.spoiler_mode)?;
                (Some(sanitized), hit)
            }
            None => (None, false),
        };

        self.has_prev = true;
        self.prev_seq = frame.frame_seq;
        self.prev_ts_ms = frame.timestamp_ms;
        self.accepted_count = self.accepted_count.saturating_add(1);
        if commentary_scrubbed {
            self.scrubbed_commentary_count = self.scrubbed_commentary_count.saturating_add(1);
        }

        let mut h = self.running_hash;
        h = fnv1a_64_update(h, &frame.frame_seq.to_le_bytes());
        h = fnv1a_64_update(h, &frame.timestamp_ms.to_le_bytes());
        h = fnv1a_64_update(h, &[frame.active_seat, u8::from(commentary_scrubbed)]);
        if let Some(text) = commentary.as_deref() {
            h = fnv1a_64_update(h, &[1]);
            h = fnv1a_64_update(h, &(text.len() as u64).to_le_bytes());
            h = fnv1a_64_update(h, text.as_bytes());
        } else {
            h = fnv1a_64_update(h, &[0]);
        }
        self.running_hash = h;

        Ok(ValidatedReplayFrame {
            frame_seq: frame.frame_seq,
            timestamp_ms: frame.timestamp_ms,
            active_seat: frame.active_seat,
            commentary,
            commentary_scrubbed,
            stream_digest_hex: self.stream_digest_hex(),
        })
    }
}

/// Authoritative seat snapshot including closed-decklist and hidden-hand zones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedDecklistSeatSnapshot {
    /// Zero-based seat identifier.
    pub seat_id: u8,
    /// Publicly visible commanders.
    pub public_commanders: Vec<String>,
    /// Publicly visible graveyard cards.
    pub public_graveyard: Vec<String>,
    /// Private hand cards.
    pub hand: Vec<String>,
    /// Private remaining library order (top-to-bottom).
    pub library_order: Vec<String>,
    /// Whether this seat registered a closed (private) decklist.
    pub decklist_closed: bool,
    /// Full registered decklist card names.
    pub decklist_cards: Vec<String>,
}

/// Viewer-safe projection of a [`ClosedDecklistSeatSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedClosedDecklistSeat {
    /// Zero-based seat identifier.
    pub seat_id: u8,
    /// Viewer scope applied to this projection (reuses [`ReplayViewScope`]).
    pub view: ReplayViewScope,
    /// Publicly visible commanders.
    pub public_commanders: Vec<String>,
    /// Publicly visible graveyard cards.
    pub public_graveyard: Vec<String>,
    /// Public opaque hand card count.
    pub hand_count: usize,
    /// Public opaque library count.
    pub library_count: usize,
    /// Public opaque decklist size.
    pub decklist_size: usize,
    /// Whether this seat's decklist is closed.
    pub decklist_closed: bool,
    /// Revealed hand cards (strictly `None` for non-owners and spectators).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_hand: Option<Vec<String>>,
    /// Revealed library order (strictly `None` except post-game judge).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_library_order: Option<Vec<String>>,
    /// Revealed decklist cards (strictly `None` for non-owners/spectators when closed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_decklist: Option<Vec<String>>,
}

impl RedactedClosedDecklistSeat {
    /// Returns `true` if `card_name` appears in any revealed private field.
    #[must_use]
    pub fn exposes_private_card(&self, card_name: &str) -> bool {
        self.visible_hand
            .as_ref()
            .is_some_and(|cards| cards.iter().any(|c| c == card_name))
            || self
                .visible_library_order
                .as_ref()
                .is_some_and(|cards| cards.iter().any(|c| c == card_name))
            || self
                .visible_decklist
                .as_ref()
                .is_some_and(|cards| cards.iter().any(|c| c == card_name))
    }
}

/// Pure exposure matrix shared between runtime projection and Kani proofs.
///
/// Returns `(expose_hand, expose_library_order, expose_decklist)`.
#[must_use]
pub const fn closed_replay_exposure(
    view: ReplayViewScope,
    owner_seat: u8,
    match_finished: bool,
    decklist_closed: bool,
) -> (bool, bool, bool) {
    match view {
        ReplayViewScope::PostGameJudge => {
            if match_finished {
                (true, true, true)
            } else {
                (false, false, false)
            }
        }
        ReplayViewScope::BroadcastSpectator => (false, false, !decklist_closed),
        ReplayViewScope::Seat(viewer_seat) => {
            if viewer_seat == owner_seat {
                (true, false, true)
            } else {
                (false, false, !decklist_closed)
            }
        }
    }
}

/// Projects a [`ClosedDecklistSeatSnapshot`] using the crate's existing [`ReplayViewScope`].
///
/// Fails closed with [`FrameGuardError::JudgeViewBeforeMatchEnd`] when
/// `ReplayViewScope::PostGameJudge` is requested while `match_finished == false`.
pub fn project_closed_decklist_seat(
    snapshot: &ClosedDecklistSeatSnapshot,
    view: ReplayViewScope,
    match_finished: bool,
) -> Result<RedactedClosedDecklistSeat, FrameGuardError> {
    if matches!(view, ReplayViewScope::PostGameJudge) && !match_finished {
        return Err(FrameGuardError::JudgeViewBeforeMatchEnd);
    }

    let (expose_hand, expose_library, expose_decklist) = closed_replay_exposure(
        view,
        snapshot.seat_id,
        match_finished,
        snapshot.decklist_closed,
    );

    Ok(RedactedClosedDecklistSeat {
        seat_id: snapshot.seat_id,
        view,
        public_commanders: snapshot.public_commanders.clone(),
        public_graveyard: snapshot.public_graveyard.clone(),
        hand_count: snapshot.hand.len(),
        library_count: snapshot.library_order.len(),
        decklist_size: snapshot.decklist_cards.len(),
        decklist_closed: snapshot.decklist_closed,
        visible_hand: expose_hand.then(|| snapshot.hand.clone()),
        visible_library_order: expose_library.then(|| snapshot.library_order.clone()),
        visible_decklist: expose_decklist.then(|| snapshot.decklist_cards.clone()),
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves that `check_frame_step` enforces zero-limit rejection, max-frame cap,
    /// strict frame-sequence monotonicity (`next_seq > prev_seq`), and non-decreasing
    /// timestamps (`next_ts_ms >= prev_ts_ms`). Unconditional proof (zero escapes).
    #[kani::proof]
    fn prove_frame_step_strict_monotonic_and_bounded() {
        let has_prev: bool = kani::any();
        let prev_seq: u64 = kani::any();
        let prev_ts_ms: u64 = kani::any();
        let next_seq: u64 = kani::any();
        let next_ts_ms: u64 = kani::any();
        let count_so_far: usize = kani::any();
        let max_frames: usize = kani::any();

        let verdict = check_frame_step(
            has_prev,
            prev_seq,
            prev_ts_ms,
            next_seq,
            next_ts_ms,
            count_so_far,
            max_frames,
        );

        if verdict == FrameStepVerdict::Accepted {
            assert!(max_frames > 0);
            assert!(count_so_far < max_frames);
            if has_prev {
                assert!(next_seq > prev_seq);
                assert!(next_ts_ms >= prev_ts_ms);
            }
        } else {
            let must_reject = max_frames == 0
                || count_so_far >= max_frames
                || (has_prev && next_seq <= prev_seq)
                || (has_prev && next_ts_ms < prev_ts_ms);
            assert!(must_reject);
        }
    }

    /// Proves that non-owners and spectators never see private hand, library order,
    /// or closed decklists, and that even owners never see library order.
    /// Unconditional proof (zero escapes).
    #[kani::proof]
    fn prove_closed_decklist_and_hand_isolation() {
        let view_kind: u8 = kani::any();
        let viewer_seat: u8 = kani::any();
        let owner_seat: u8 = kani::any();
        let match_finished: bool = kani::any();
        let decklist_closed: bool = kani::any();

        let view = match view_kind % 3 {
            0 => ReplayViewScope::BroadcastSpectator,
            1 => ReplayViewScope::Seat(viewer_seat),
            _ => ReplayViewScope::PostGameJudge,
        };

        let (hand, library, decklist) =
            closed_replay_exposure(view, owner_seat, match_finished, decklist_closed);

        match view {
            ReplayViewScope::BroadcastSpectator => {
                assert!(!hand);
                assert!(!library);
                assert!(decklist == !decklist_closed);
            }
            ReplayViewScope::Seat(s) if s == owner_seat => {
                assert!(hand);
                assert!(!library);
                assert!(decklist);
            }
            ReplayViewScope::Seat(_) => {
                assert!(!hand);
                assert!(!library);
                assert!(decklist == !decklist_closed);
            }
            ReplayViewScope::PostGameJudge => {
                if match_finished {
                    assert!(hand && library && decklist);
                } else {
                    assert!(!hand && !library && !decklist);
                }
            }
        }
    }
}
