//! Anti-ghosting spectator broadcast delay ring buffer and fail-closed
//! Fog-of-War hidden-information projection strip.
//!
//! Reuses `crate::delay::{BroadcastAccessMode, MAX_DELAY_TICKS}`,
//! `crate::sidebar::DecklistRedactionMode`, and `ef_core::digest::fnv1a_64`.
//!
//! Default features `[]` zero-Bevy, `#![forbid(unsafe_code)]`, pure integer,
//! zero floats, zero `HashMap`/`std::time`/`rand`, `wasm32`-clean, pure ASCII.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::delay::{BroadcastAccessMode, MAX_DELAY_TICKS};
use crate::fnv1a_64;
use crate::sidebar::DecklistRedactionMode;

/// Hard upper bound on retained frames inside [`AntiGhostDelayRing`].
pub const MAX_ANTI_GHOST_CAPACITY: usize = 2_048;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const SPECTATOR_DELAY_FOW_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by [`AntiGhostDelayRing`] and FoW projection helpers.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AntiGhostError {
    /// Delay exceeded `MAX_DELAY_TICKS`.
    #[error("delay_ticks {delay_ticks} exceeds MAX_DELAY_TICKS {MAX_DELAY_TICKS}")]
    InvalidDelayTicks { delay_ticks: u64 },
    /// Ring capacity must be in `1..=MAX_ANTI_GHOST_CAPACITY`.
    #[error("capacity {capacity} out of bounds (expected 1..={MAX_ANTI_GHOST_CAPACITY})")]
    InvalidCapacity { capacity: usize },
    /// Frame ticks must strictly increase on push.
    #[error("non-monotonic frame_tick {frame_tick} (last tick {last_tick})")]
    NonMonotonicTick { frame_tick: u64, last_tick: u64 },
    /// Requested frame is newer than `now_tick - delay_ticks`.
    #[error(
        "frame at tick {frame_tick} withheld by anti-ghost delay {delay_ticks} at now_tick {now_tick}"
    )]
    WithheldByDelay {
        frame_tick: u64,
        now_tick: u64,
        delay_ticks: u64,
    },
    /// Requested frame tick is not present in the ring buffer.
    #[error("frame at tick {frame_tick} not found in anti-ghost buffer")]
    FrameMissing { frame_tick: u64 },
}

/// Pure anti-ghosting predicate: returns `true` strictly iff
/// `now_tick >= frame_tick` AND `now_tick - frame_tick >= delay_ticks`.
#[must_use]
pub const fn is_tick_visible_anti_ghost(frame_tick: u64, now_tick: u64, delay_ticks: u64) -> bool {
    if now_tick < frame_tick {
        return false;
    }
    now_tick - frame_tick >= delay_ticks
}

/// Pure scalar check: spectators never see closed decklists (`decklists_visible == false`).
#[must_use]
pub const fn spectator_exposes_decklist_pure(
    access_mode: BroadcastAccessMode,
    decklists_visible: bool,
) -> bool {
    if !decklists_visible {
        return false;
    }
    match access_mode {
        BroadcastAccessMode::PublicDelayed
        | BroadcastAccessMode::PublicLiveRedacted
        | BroadcastAccessMode::CasterLive
        | BroadcastAccessMode::Replay => true,
    }
}

/// Pure scalar check: private hands and face-down cards are hidden from public spectators.
#[must_use]
pub const fn spectator_exposes_private_cards_pure(access_mode: BroadcastAccessMode) -> bool {
    access_mode.can_view_private_hands()
}

/// Authoritative per-seat snapshot ingested into [`AntiGhostDelayRing`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorSeatRaw {
    pub seat_id: u8,
    pub life: i32,
    pub public_board: Vec<String>,
    pub hand_cards: Vec<String>,
    pub face_down_cards: Vec<String>,
    pub library_order: Vec<String>,
    pub decklist_cards: Vec<String>,
}

/// Authoritative frame stored inside [`AntiGhostDelayRing`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AntiGhostFrame {
    pub tick: u64,
    pub turn: u32,
    pub seats: Vec<SpectatorSeatRaw>,
}

/// Privacy-stripped per-seat view safe for broadcast rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorSeatStripped {
    pub seat_id: u8,
    pub life: i32,
    pub public_board: Vec<String>,
    pub hand_count: usize,
    pub face_down_count: usize,
    pub library_count: usize,
    pub decklist_count: usize,
    /// Empty for public spectators.
    pub visible_hand_cards: Vec<String>,
    /// Empty for public spectators.
    pub visible_face_down_cards: Vec<String>,
    /// Empty whenever `decklists_visible == false`.
    pub visible_decklist_cards: Vec<String>,
    /// Always empty: library order is never exposed to broadcast viewers.
    pub visible_library_order: Vec<String>,
}

/// Complete delay-gated, hidden-info-stripped spectator frame projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorFrameStripped {
    pub frame_tick: u64,
    pub now_tick: u64,
    pub delay_ticks: u64,
    pub turn: u32,
    pub access_mode: BroadcastAccessMode,
    pub redaction_mode: DecklistRedactionMode,
    pub decklists_visible: bool,
    pub seats: Vec<SpectatorSeatStripped>,
    pub digest: u64,
}

/// Bounded monotonic anti-ghosting delay ring buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AntiGhostDelayRing {
    delay_ticks: u64,
    capacity: usize,
    last_pushed_tick: Option<u64>,
    evicted_count: u64,
    frames: VecDeque<AntiGhostFrame>,
}

impl AntiGhostDelayRing {
    /// Creates a validated anti-ghosting delay ring buffer.
    pub fn new(delay_ticks: u64, capacity: usize) -> Result<Self, AntiGhostError> {
        if delay_ticks > MAX_DELAY_TICKS {
            return Err(AntiGhostError::InvalidDelayTicks { delay_ticks });
        }
        if capacity == 0 || capacity > MAX_ANTI_GHOST_CAPACITY {
            return Err(AntiGhostError::InvalidCapacity { capacity });
        }
        Ok(Self {
            delay_ticks,
            capacity,
            last_pushed_tick: None,
            evicted_count: 0,
            frames: VecDeque::with_capacity(capacity.min(64)),
        })
    }

    /// Configured anti-ghosting delay in ticks.
    #[must_use]
    pub const fn delay_ticks(&self) -> u64 {
        self.delay_ticks
    }

    /// Configured maximum retained frame count.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Number of currently retained frames.
    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Returns `true` when empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Total frames evicted due to capacity cap.
    #[must_use]
    pub const fn evicted_count(&self) -> u64 {
        self.evicted_count
    }

    /// Pushes a strictly monotonic frame, evicting the oldest if at capacity.
    pub fn push(&mut self, frame: AntiGhostFrame) -> Result<(), AntiGhostError> {
        if let Some(last_tick) = self.last_pushed_tick
            && frame.tick <= last_tick
        {
            return Err(AntiGhostError::NonMonotonicTick {
                frame_tick: frame.tick,
                last_tick,
            });
        }
        if self.frames.len() >= self.capacity {
            let _ = self.frames.pop_front();
            self.evicted_count = self.evicted_count.saturating_add(1);
        }
        self.last_pushed_tick = Some(frame.tick);
        self.frames.push_back(frame);
        Ok(())
    }

    /// Projects the latest frame visible at `now_tick` under `access_mode`.
    ///
    /// Returns `None` if no frame has cleared `now_tick - delay_ticks` under `PublicDelayed`.
    #[must_use]
    pub fn project_latest(
        &self,
        now_tick: u64,
        access_mode: BroadcastAccessMode,
        decklists_visible: bool,
    ) -> Option<SpectatorFrameStripped> {
        let bypass = access_mode.can_bypass_delay();
        let frame = self.frames.iter().rev().find(|f| {
            if bypass {
                f.tick <= now_tick
            } else {
                is_tick_visible_anti_ghost(f.tick, now_tick, self.delay_ticks)
            }
        })?;
        Some(project_frame_stripped(
            frame,
            now_tick,
            self.delay_ticks,
            access_mode,
            decklists_visible,
        ))
    }

    /// Projects a specific `frame_tick` at `now_tick`, failing closed if withheld or missing.
    pub fn project_tick(
        &self,
        frame_tick: u64,
        now_tick: u64,
        access_mode: BroadcastAccessMode,
        decklists_visible: bool,
    ) -> Result<SpectatorFrameStripped, AntiGhostError> {
        let bypass = access_mode.can_bypass_delay();
        if !bypass && !is_tick_visible_anti_ghost(frame_tick, now_tick, self.delay_ticks) {
            return Err(AntiGhostError::WithheldByDelay {
                frame_tick,
                now_tick,
                delay_ticks: self.delay_ticks,
            });
        }
        let frame = self
            .frames
            .iter()
            .find(|f| f.tick == frame_tick)
            .ok_or(AntiGhostError::FrameMissing { frame_tick })?;
        Ok(project_frame_stripped(
            frame,
            now_tick,
            self.delay_ticks,
            access_mode,
            decklists_visible,
        ))
    }
}

/// Strips hidden zones from `frame` honoring `access_mode` and `decklists_visible`.
#[must_use]
pub fn project_frame_stripped(
    frame: &AntiGhostFrame,
    now_tick: u64,
    delay_ticks: u64,
    access_mode: BroadcastAccessMode,
    decklists_visible: bool,
) -> SpectatorFrameStripped {
    let show_private = spectator_exposes_private_cards_pure(access_mode);
    let show_decklist = spectator_exposes_decklist_pure(access_mode, decklists_visible);
    let redaction_mode = if show_private && show_decklist {
        DecklistRedactionMode::UnredactedCaster
    } else {
        DecklistRedactionMode::RedactedPublic
    };

    let mut digest_buf = format!(
        "AGF:{}:{}:{}:{}:",
        frame.tick,
        frame.turn,
        u8::from(show_private),
        u8::from(show_decklist)
    );
    let seats = frame
        .seats
        .iter()
        .map(|s| {
            let visible_hand_cards = if show_private {
                s.hand_cards.clone()
            } else {
                Vec::new()
            };
            let visible_face_down_cards = if show_private {
                s.face_down_cards.clone()
            } else {
                Vec::new()
            };
            let visible_decklist_cards = if show_decklist {
                s.decklist_cards.clone()
            } else {
                Vec::new()
            };
            digest_buf.push_str(&format!(
                "{}:{}:{}:{}:{}:{};",
                s.seat_id,
                s.life,
                s.public_board.len(),
                visible_hand_cards.len(),
                visible_face_down_cards.len(),
                visible_decklist_cards.len()
            ));
            SpectatorSeatStripped {
                seat_id: s.seat_id,
                life: s.life,
                public_board: s.public_board.clone(),
                hand_count: s.hand_cards.len(),
                face_down_count: s.face_down_cards.len(),
                library_count: s.library_order.len(),
                decklist_count: s.decklist_cards.len(),
                visible_hand_cards,
                visible_face_down_cards,
                visible_decklist_cards,
                visible_library_order: Vec::new(),
            }
        })
        .collect();

    SpectatorFrameStripped {
        frame_tick: frame.tick,
        now_tick,
        delay_ticks,
        turn: frame.turn,
        access_mode,
        redaction_mode,
        decklists_visible,
        seats,
        digest: fnv1a_64(digest_buf.as_bytes()),
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: `is_tick_visible_anti_ghost` strictly blocks frames newer
    /// than `now_tick - delay_ticks` or from the future.
    #[kani::proof]
    fn prove_anti_ghost_blocks_frames_newer_than_cutoff() {
        let frame_tick: u64 = kani::any();
        let now_tick: u64 = kani::any();
        let delay: u64 = kani::any();
        let visible = is_tick_visible_anti_ghost(frame_tick, now_tick, delay);
        if now_tick < frame_tick {
            assert!(!visible);
        } else if now_tick - frame_tick < delay {
            assert!(!visible);
        } else {
            assert!(visible);
        }
    }

    /// Zero-escape proof: closed decklists are never exposed and public spectators
    /// never see private hands or face-down cards.
    #[kani::proof]
    fn prove_spectator_hidden_info_stripped_fail_closed() {
        let caster: bool = kani::any();
        let deck_vis: bool = kani::any();
        let mode = if caster {
            BroadcastAccessMode::CasterLive
        } else {
            BroadcastAccessMode::PublicDelayed
        };
        if !deck_vis {
            assert!(!spectator_exposes_decklist_pure(mode, false));
        }
        if !caster {
            assert!(!spectator_exposes_private_cards_pure(mode));
        }
    }
}
