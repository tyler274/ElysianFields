//! Pure-integer bounded replay frame scrubbing (`0..frame_count`), strict
//! per-seat Fog-of-War perspective projection (blocking `Omniscient` while a
//! match is live), and automatic Commander highlight bookmarking.
//!
//! Reuses `crate::perspective::PerspectiveMode`,
//! `crate::anti_tamper_and_privacy_guard::{clamp_scrub_index, resolve_seek_index}`,
//! and `ef_commander_live_session::fnv1a_64` (zero duplicate enums or hash helpers).
//!
//! Default features `[]` zero-Bevy, `#![forbid(unsafe_code)]`, pure integer,
//! zero floats, zero `HashMap`/`std::time`/`rand`, `wasm32`-clean, pure ASCII.

use ef_commander_live_session::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::anti_tamper_and_privacy_guard::{clamp_scrub_index, resolve_seek_index};
use crate::perspective::PerspectiveMode;

/// Fixed 4-player Commander pod seat count.
pub const SCRUB_POD_SEATS: usize = 4;

/// Token-wipe threshold triggering an automatic `TokenWipe` bookmark.
pub const BOOKMARK_TOKEN_WIPE_THRESHOLD: u32 = 10;

/// Stack-depth threshold triggering an automatic `DeepStack` bookmark.
pub const BOOKMARK_DEEP_STACK_THRESHOLD: u32 = 6;

/// Single-commander lethal damage threshold triggering `LethalCommanderDamage`.
pub const BOOKMARK_LETHAL_CMDR_DAMAGE_THRESHOLD: u32 = 21;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const REPLAY_SCRUB_FOW_KANI_HARNESS_COUNT: usize = 2;

/// Errors emitted by bounded scrub and Fog-of-War perspective checks.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScrubFowError {
    /// Cannot scrub or project an empty replay timeline.
    #[error("empty replay timeline")]
    EmptyTimeline,
    /// Seek target fell outside `0..frame_count`.
    #[error("seek index {target} out of range (frame_count {frame_count})")]
    SeekOutOfBounds { target: usize, frame_count: usize },
    /// `PerspectiveMode::Omniscient` is strictly forbidden while the match is live.
    #[error("omniscient spectator mode is forbidden until the match is finalized")]
    OmniscientDisallowedWhileLive,
    /// Seat index exceeded `0..SCRUB_POD_SEATS`.
    #[error("invalid seat index {seat} (expected 0..{SCRUB_POD_SEATS})")]
    InvalidSeat { seat: u8 },
}

/// Pure scalar check: `Omniscient` is allowed ONLY once `match_finalized == true`.
#[must_use]
pub const fn is_omniscient_allowed_pure(
    perspective: PerspectiveMode,
    match_finalized: bool,
) -> bool {
    match perspective {
        PerspectiveMode::Omniscient => match_finalized,
        PerspectiveMode::Seat(_) | PerspectiveMode::SpectatorPublic => true,
    }
}

/// Pure scalar check determining whether `viewer` may read `seat_index`'s private hand.
#[must_use]
pub const fn can_view_seat_hand_pure(
    perspective: PerspectiveMode,
    match_finalized: bool,
    seat_index: u8,
) -> bool {
    match perspective {
        PerspectiveMode::Seat(viewer) => viewer == seat_index,
        PerspectiveMode::SpectatorPublic => false,
        PerspectiveMode::Omniscient => match_finalized,
    }
}

/// Pure-integer threshold classifier for automatic replay highlight bookmarks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoBookmarkKind {
    TokenWipe,
    DeepStack,
    LethalCommanderDamage,
    GameWin,
}

/// Automatic highlight bookmark pinned to a specific replay frame index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoHighlightBookmark {
    pub frame_index: usize,
    pub tick: u64,
    pub kind: AutoBookmarkKind,
    pub magnitude: u32,
}

/// Authoritative per-seat snapshot stored in a [`ScrubReplayFrame`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScrubSeatSnapshot {
    pub seat_index: u8,
    pub life: i32,
    pub hand_cards: Vec<String>,
    pub public_permanents: Vec<String>,
    pub library_count: usize,
}

/// Authoritative frame entry inside a bounded 4-player Commander scrub timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScrubReplayFrame {
    pub frame_index: usize,
    pub tick: u64,
    pub tokens_wiped: u32,
    pub stack_depth: u32,
    pub max_commander_damage: u32,
    pub game_won_by_seat: Option<u8>,
    pub seats: [ScrubSeatSnapshot; SCRUB_POD_SEATS],
}

/// Privacy-redacted per-seat view emitted by [`project_frame_fow`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FowProjectedSeat {
    pub seat_index: u8,
    pub life: i32,
    pub public_permanents: Vec<String>,
    pub hand_count: usize,
    pub library_count: usize,
    /// Strictly populated ONLY when [`can_view_seat_hand_pure`] returns `true`.
    pub visible_hand_cards: Vec<String>,
}

/// Complete Fog-of-War redacted frame projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FowFrameProjection {
    pub frame_index: usize,
    pub tick: u64,
    pub perspective: PerspectiveMode,
    pub match_finalized: bool,
    pub seats: [FowProjectedSeat; SCRUB_POD_SEATS],
    pub digest: u64,
}

/// Pure-integer bounded scrub cursor over `0..frame_count`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedScrubCursor {
    frame_count: usize,
    current_index: usize,
}

impl BoundedScrubCursor {
    /// Creates a bounded cursor starting at frame `0`.
    pub fn new(frame_count: usize) -> Result<Self, ScrubFowError> {
        if frame_count == 0 {
            return Err(ScrubFowError::EmptyTimeline);
        }
        Ok(Self {
            frame_count,
            current_index: 0,
        })
    }

    /// Current frame index (`0..frame_count`).
    #[must_use]
    pub const fn current_index(&self) -> usize {
        self.current_index
    }

    /// Total frames in the timeline.
    #[must_use]
    pub const fn frame_count(&self) -> usize {
        self.frame_count
    }

    /// Jumps to an exact frame index or returns [`ScrubFowError::SeekOutOfBounds`].
    pub fn seek(&mut self, target: usize) -> Result<usize, ScrubFowError> {
        let idx =
            resolve_seek_index(target, self.frame_count).ok_or(ScrubFowError::SeekOutOfBounds {
                target,
                frame_count: self.frame_count,
            })?;
        self.current_index = idx;
        Ok(idx)
    }

    /// Steps forward or backward, clamping safely into `0..frame_count`.
    pub fn scrub_by(&mut self, delta: i64) -> usize {
        let idx = clamp_scrub_index(delta, self.current_index, self.frame_count)
            .unwrap_or(self.current_index);
        self.current_index = idx;
        idx
    }

    /// Advances by exactly one frame, clamping at `frame_count - 1`.
    pub fn step_forward(&mut self) -> usize {
        self.scrub_by(1)
    }

    /// Moves back by exactly one frame, clamping at `0`.
    pub fn step_backward(&mut self) -> usize {
        self.scrub_by(-1)
    }
}

/// Projects `frame` through strict Fog-of-War rules for `perspective`.
///
/// Rejects `PerspectiveMode::Omniscient` while `match_finalized == false`,
/// and rejects invalid `PerspectiveMode::Seat(s)` where `s >= 4`.
pub fn project_frame_fow(
    frame: &ScrubReplayFrame,
    perspective: PerspectiveMode,
    match_finalized: bool,
) -> Result<FowFrameProjection, ScrubFowError> {
    if !is_omniscient_allowed_pure(perspective, match_finalized) {
        return Err(ScrubFowError::OmniscientDisallowedWhileLive);
    }
    if let PerspectiveMode::Seat(viewer) = perspective
        && usize::from(viewer) >= SCRUB_POD_SEATS
    {
        return Err(ScrubFowError::InvalidSeat { seat: viewer });
    }

    let mut digest_buf = format!(
        "FOW:{}:{}:{}:",
        frame.frame_index,
        frame.tick,
        u8::from(match_finalized)
    );
    let seats = std::array::from_fn(|idx| {
        let src = &frame.seats[idx];
        let show_hand = can_view_seat_hand_pure(perspective, match_finalized, src.seat_index);
        let visible_hand_cards = if show_hand {
            src.hand_cards.clone()
        } else {
            Vec::new()
        };
        digest_buf.push_str(&format!(
            "{}:{}:{}:{}:{};",
            src.seat_index,
            src.life,
            src.public_permanents.len(),
            src.hand_cards.len(),
            visible_hand_cards.len()
        ));
        FowProjectedSeat {
            seat_index: src.seat_index,
            life: src.life,
            public_permanents: src.public_permanents.clone(),
            hand_count: src.hand_cards.len(),
            library_count: src.library_count,
            visible_hand_cards,
        }
    });

    Ok(FowFrameProjection {
        frame_index: frame.frame_index,
        tick: frame.tick,
        perspective,
        match_finalized,
        seats,
        digest: fnv1a_64(digest_buf.as_bytes()),
    })
}

/// Evaluates whether `tokens_wiped` hits the automatic `TokenWipe` bookmark threshold.
#[must_use]
pub const fn triggers_token_wipe_bookmark(tokens_wiped: u32) -> bool {
    tokens_wiped >= BOOKMARK_TOKEN_WIPE_THRESHOLD
}

/// Evaluates whether `stack_depth` hits the automatic `DeepStack` bookmark threshold.
#[must_use]
pub const fn triggers_deep_stack_bookmark(stack_depth: u32) -> bool {
    stack_depth >= BOOKMARK_DEEP_STACK_THRESHOLD
}

/// Evaluates whether `max_commander_damage` hits `LethalCommanderDamage` threshold.
#[must_use]
pub const fn triggers_lethal_cmdr_bookmark(max_commander_damage: u32) -> bool {
    max_commander_damage >= BOOKMARK_LETHAL_CMDR_DAMAGE_THRESHOLD
}

/// Scans a slice of frames and emits deterministic automatic highlight bookmarks.
#[must_use]
pub fn collect_auto_bookmarks(frames: &[ScrubReplayFrame]) -> Vec<AutoHighlightBookmark> {
    let mut out = Vec::new();
    for frame in frames {
        if triggers_token_wipe_bookmark(frame.tokens_wiped) {
            out.push(AutoHighlightBookmark {
                frame_index: frame.frame_index,
                tick: frame.tick,
                kind: AutoBookmarkKind::TokenWipe,
                magnitude: frame.tokens_wiped,
            });
        }
        if triggers_deep_stack_bookmark(frame.stack_depth) {
            out.push(AutoHighlightBookmark {
                frame_index: frame.frame_index,
                tick: frame.tick,
                kind: AutoBookmarkKind::DeepStack,
                magnitude: frame.stack_depth,
            });
        }
        if triggers_lethal_cmdr_bookmark(frame.max_commander_damage) {
            out.push(AutoHighlightBookmark {
                frame_index: frame.frame_index,
                tick: frame.tick,
                kind: AutoBookmarkKind::LethalCommanderDamage,
                magnitude: frame.max_commander_damage,
            });
        }
        if let Some(winner) = frame.game_won_by_seat {
            out.push(AutoHighlightBookmark {
                frame_index: frame.frame_index,
                tick: frame.tick,
                kind: AutoBookmarkKind::GameWin,
                magnitude: u32::from(winner),
            });
        }
    }
    out
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: `Omniscient` is never permitted while live, and non-owning
    /// seats never see private hand cards under `Seat(viewer)` or `SpectatorPublic`.
    #[kani::proof]
    fn prove_scrub_bounds_and_omniscient_live_blocked() {
        let finalized: bool = kani::any();
        let viewer: u8 = kani::any();
        let seat: u8 = kani::any();

        assert_eq!(
            is_omniscient_allowed_pure(PerspectiveMode::Omniscient, finalized),
            finalized
        );
        assert!(is_omniscient_allowed_pure(
            PerspectiveMode::SpectatorPublic,
            finalized
        ));
        assert!(!can_view_seat_hand_pure(
            PerspectiveMode::SpectatorPublic,
            finalized,
            seat
        ));
        assert_eq!(
            can_view_seat_hand_pure(PerspectiveMode::Seat(viewer), finalized, seat),
            viewer == seat
        );
    }

    /// Zero-escape proof: automatic highlight bookmark predicates match exact thresholds.
    #[kani::proof]
    fn prove_auto_bookmark_thresholds_exact() {
        let wiped: u32 = kani::any();
        let depth: u32 = kani::any();
        let dmg: u32 = kani::any();
        assert_eq!(
            triggers_token_wipe_bookmark(wiped),
            wiped >= BOOKMARK_TOKEN_WIPE_THRESHOLD
        );
        assert_eq!(
            triggers_deep_stack_bookmark(depth),
            depth >= BOOKMARK_DEEP_STACK_THRESHOLD
        );
        assert_eq!(
            triggers_lethal_cmdr_bookmark(dmg),
            dmg >= BOOKMARK_LETHAL_CMDR_DAMAGE_THRESHOLD
        );
    }
}
