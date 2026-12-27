//! Anti-snipe delay ring buffer guard, closed-decklist & private-hand caster
//! redaction reusing `ef_commander_lobby::{DecklistPrivacyMode, decklist_projection_mask}`,
//! and pure-integer BPS win-probability / top-deck odds bounds.
//!
//! Offline-only, zero-Bevy default, `#![forbid(unsafe_code)]`, `wasm32`-clean,
//! zero `std::time`/`rand`/`HashMap`, zero floats, and pure ASCII.

use std::collections::VecDeque;

use ef_commander_lobby::{DecklistPrivacyMode, decklist_projection_mask};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::overlay::SpectatorOverlayMode;
use crate::win_prob::TOTAL_WIN_PROB_BPS;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const ANTI_SNIPE_GUARD_KANI_HARNESS_COUNT: usize = 2;

/// Hard upper bound on configurable ring-buffer capacity to prevent unbounded memory growth.
pub const MAX_ANTI_SNIPE_RING_CAPACITY: usize = 4_096;

/// Hard upper bound on configurable broadcast delay ticks (`u32::MAX / 2` avoids wrap confusion).
pub const MAX_ANTI_SNIPE_DELAY_TICKS: u32 = 1_000_000;

/// Errors emitted by anti-snipe ring buffer and BPS distribution guards.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AntiSnipeError {
    /// Ring buffer capacity must be in `1..=MAX_ANTI_SNIPE_RING_CAPACITY`.
    #[error(
        "invalid anti-snipe ring capacity {capacity} (expected 1..={MAX_ANTI_SNIPE_RING_CAPACITY})"
    )]
    InvalidCapacity {
        /// Supplied capacity.
        capacity: usize,
    },
    /// Required delay ticks exceeded `MAX_ANTI_SNIPE_DELAY_TICKS`.
    #[error("invalid anti-snipe delay ticks {delay_ticks} (max {MAX_ANTI_SNIPE_DELAY_TICKS})")]
    InvalidDelayTicks {
        /// Supplied delay ticks.
        delay_ticks: u32,
    },
    /// Pushed frame tick was not strictly greater than the previous frame tick.
    #[error("non-monotonic frame tick {frame_tick} (last tick {last_tick})")]
    NonMonotonicTick {
        /// Incoming frame tick.
        frame_tick: u64,
        /// Most recently accepted frame tick.
        last_tick: u64,
    },
    /// A BPS entry exceeded [`TOTAL_WIN_PROB_BPS`].
    #[error("bps entry {value} exceeds maximum {TOTAL_WIN_PROB_BPS}")]
    BpsEntryOutOfRange {
        /// Invalid basis-point entry.
        value: u16,
    },
    /// Sum of BPS entries exceeded [`TOTAL_WIN_PROB_BPS`].
    #[error("bps distribution sum {sum} exceeds maximum {TOTAL_WIN_PROB_BPS}")]
    BpsSumExceeded {
        /// Computed basis-point sum.
        sum: u32,
    },
}

/// Pure scalar delay-clearance predicate for anti-snipe broadcast gating.
///
/// Returns `true` strictly when `current_tick >= frame_tick` AND
/// `current_tick - frame_tick >= u64::from(required_delay_ticks)`.
#[must_use]
pub const fn is_frame_delay_cleared(
    frame_tick: u64,
    current_tick: u64,
    required_delay_ticks: u32,
) -> bool {
    if current_tick < frame_tick {
        return false;
    }
    current_tick - frame_tick >= required_delay_ticks as u64
}

/// Configuration for [`AntiSnipeDelayRing`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AntiSnipeRingConfig {
    /// Minimum tick age required before any frame may leave the buffer.
    pub required_delay_ticks: u32,
    /// Maximum retained frames in the bounded ring buffer.
    pub capacity: usize,
}

impl AntiSnipeRingConfig {
    /// Validates capacity and delay bounds before ring construction.
    pub const fn validate(self) -> Result<(), AntiSnipeError> {
        if self.capacity == 0 || self.capacity > MAX_ANTI_SNIPE_RING_CAPACITY {
            return Err(AntiSnipeError::InvalidCapacity {
                capacity: self.capacity,
            });
        }
        if self.required_delay_ticks > MAX_ANTI_SNIPE_DELAY_TICKS {
            return Err(AntiSnipeError::InvalidDelayTicks {
                delay_ticks: self.required_delay_ticks,
            });
        }
        Ok(())
    }
}

/// Per-seat snapshot stored inside [`AntiSnipeFrame`].
///
/// Library order and face-down exile zones are intentionally never stored in the ring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AntiSnipeSeatPayload {
    /// Seat identifier.
    pub player_id: PlayerId,
    /// Designated public commanders.
    pub commanders: Vec<String>,
    /// Private hand cards (only revealed after delay expiry in caster mode).
    pub hand_cards: Vec<String>,
    /// Full decklist cards (strictly redacted unless `DecklistPrivacyMode::FullOpenDecklists`).
    pub decklist_cards: Vec<String>,
    /// Diagnostic messages (only exposed when the projection mask permits).
    pub validation_messages: Vec<String>,
    /// Opaque count of cards remaining in library (never card names).
    pub library_count: usize,
    /// Opaque count of face-down exiled cards (never card names).
    pub exile_face_down_count: usize,
}

/// Broadcast frame stored inside [`AntiSnipeDelayRing`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AntiSnipeFrame {
    /// Authoritative simulation tick at capture time.
    pub tick: u64,
    /// Per-seat payloads (library order and face-down exile names excluded by construction).
    pub seats: Vec<AntiSnipeSeatPayload>,
}

/// Bounded monotonic delay ring buffer that strictly blocks premature frame access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AntiSnipeDelayRing {
    config: AntiSnipeRingConfig,
    last_pushed_tick: Option<u64>,
    evicted_count: u64,
    frames: VecDeque<AntiSnipeFrame>,
}

impl AntiSnipeDelayRing {
    /// Constructs a validated bounded anti-snipe ring buffer.
    pub fn new(config: AntiSnipeRingConfig) -> Result<Self, AntiSnipeError> {
        config.validate()?;
        Ok(Self {
            config,
            last_pushed_tick: None,
            evicted_count: 0,
            frames: VecDeque::with_capacity(config.capacity.min(64)),
        })
    }

    /// Configured required delay ticks.
    #[must_use]
    pub const fn required_delay_ticks(&self) -> u32 {
        self.config.required_delay_ticks
    }

    /// Configured maximum retained frames.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.config.capacity
    }

    /// Current number of buffered frames.
    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Returns `true` when no frames are buffered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Total frames evicted due to reaching `capacity`.
    #[must_use]
    pub const fn evicted_count(&self) -> u64 {
        self.evicted_count
    }

    /// Pushes a strictly monotonic frame into the ring, evicting the oldest frame if at capacity.
    pub fn push(&mut self, frame: AntiSnipeFrame) -> Result<(), AntiSnipeError> {
        if let Some(last_tick) = self.last_pushed_tick
            && frame.tick <= last_tick
        {
            return Err(AntiSnipeError::NonMonotonicTick {
                frame_tick: frame.tick,
                last_tick,
            });
        }
        if self.frames.len() >= self.config.capacity {
            let _ = self.frames.pop_front();
            self.evicted_count = self.evicted_count.saturating_add(1);
        }
        self.last_pushed_tick = Some(frame.tick);
        self.frames.push_back(frame);
        Ok(())
    }

    /// Returns the newest buffered frame whose age satisfies `>= required_delay_ticks`.
    ///
    /// Strictly returns `None` if no frame has cleared delay at `current_tick`.
    #[must_use]
    pub fn peek_latest_cleared(&self, current_tick: u64) -> Option<&AntiSnipeFrame> {
        let delay = self.config.required_delay_ticks;
        self.frames
            .iter()
            .rev()
            .find(|frame| is_frame_delay_cleared(frame.tick, current_tick, delay))
    }

    /// Consumes and returns the oldest cleared frame whose age satisfies `>= required_delay_ticks`.
    ///
    /// Strictly leaves immature frames untouched and returns `None` when none have cleared.
    pub fn pop_oldest_cleared(&mut self, current_tick: u64) -> Option<AntiSnipeFrame> {
        let delay = self.config.required_delay_ticks;
        let front = self.frames.front()?;
        if !is_frame_delay_cleared(front.tick, current_tick, delay) {
            return None;
        }
        self.frames.pop_front()
    }
}

/// Redacted per-seat projection emitted for caster booths or public spectators.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CasterRedactedSeatView {
    /// Seat identifier.
    pub player_id: PlayerId,
    /// Public commanders (empty under [`DecklistPrivacyMode::HostValidationOnly`]).
    pub visible_commanders: Vec<String>,
    /// Revealed hand cards (strictly empty unless `delay_cleared` AND `CasterHandRevealDelayed`).
    pub visible_hand_cards: Vec<String>,
    /// Revealed decklist cards (strictly empty unless mask exposes decklist cards).
    pub visible_decklist_cards: Vec<String>,
    /// Validation messages (strictly empty unless mask exposes validation messages).
    pub visible_validation_messages: Vec<String>,
    /// Opaque hand count.
    pub hand_count: usize,
    /// Opaque decklist size.
    pub decklist_size: usize,
    /// Opaque library count.
    pub library_count: usize,
    /// Opaque face-down exile count.
    pub exile_face_down_count: usize,
    /// True when the projection mask flagged this seat as redacted.
    pub is_redacted: bool,
}

/// Complete privacy-redacted frame emitted for caster or public broadcast viewers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CasterRedactedProjection {
    /// Snapshot tick.
    pub frame_tick: u64,
    /// Evaluation tick used for anti-snipe clearance.
    pub current_tick: u64,
    /// Active delay requirement.
    pub required_delay_ticks: u32,
    /// Reused lobby privacy mode.
    pub privacy_mode: DecklistPrivacyMode,
    /// Active overlay mode.
    pub overlay_mode: SpectatorOverlayMode,
    /// Redacted seat views.
    pub seats: Vec<CasterRedactedSeatView>,
}

impl CasterRedactedProjection {
    /// Returns `true` if any seat exposes revealed hand cards.
    #[must_use]
    pub fn exposes_any_hand(&self) -> bool {
        self.seats.iter().any(|s| !s.visible_hand_cards.is_empty())
    }

    /// Returns `true` if any seat exposes full decklist cards.
    #[must_use]
    pub fn exposes_any_decklist(&self) -> bool {
        self.seats
            .iter()
            .any(|s| !s.visible_decklist_cards.is_empty())
    }
}

/// Projects a delayed frame for either public spectators or delayed caster booths,
/// reusing [`ef_commander_lobby::decklist_projection_mask`] with `is_owner = false`.
///
/// Strictly returns `None` whenever `is_frame_delay_cleared(frame.tick, current_tick, required_delay_ticks)`
/// is `false`, guaranteeing zero premature leaks of hands or decklists.
#[must_use]
pub fn project_caster_frame_redacted(
    frame: &AntiSnipeFrame,
    current_tick: u64,
    required_delay_ticks: u32,
    privacy_mode: DecklistPrivacyMode,
    overlay_mode: SpectatorOverlayMode,
) -> Option<CasterRedactedProjection> {
    if !is_frame_delay_cleared(frame.tick, current_tick, required_delay_ticks) {
        return None;
    }
    let mask = decklist_projection_mask(privacy_mode, false);
    let reveal_hand = matches!(overlay_mode, SpectatorOverlayMode::CasterHandRevealDelayed);

    let seats = frame
        .seats
        .iter()
        .map(|seat| CasterRedactedSeatView {
            player_id: seat.player_id,
            visible_commanders: if mask.exposes_commanders() {
                seat.commanders.clone()
            } else {
                Vec::new()
            },
            visible_hand_cards: if reveal_hand {
                seat.hand_cards.clone()
            } else {
                Vec::new()
            },
            visible_decklist_cards: if mask.exposes_decklist_cards() {
                seat.decklist_cards.clone()
            } else {
                Vec::new()
            },
            visible_validation_messages: if mask.exposes_validation_messages() {
                seat.validation_messages.clone()
            } else {
                Vec::new()
            },
            hand_count: seat.hand_cards.len(),
            decklist_size: seat.decklist_cards.len(),
            library_count: seat.library_count,
            exile_face_down_count: seat.exile_face_down_count,
            is_redacted: mask.is_redacted(),
        })
        .collect();

    Some(CasterRedactedProjection {
        frame_tick: frame.tick,
        current_tick,
        required_delay_ticks,
        privacy_mode,
        overlay_mode,
        seats,
    })
}

/// Pure-integer top-deck draw probability in basis points (`0..=10_000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopDeckOddsBps {
    /// Probability of drawing an out on the next draw (`0..=10_000`).
    pub draw_bps: u16,
    /// Complement probability of missing (`10_000 - draw_bps` when library is non-empty, `0` when empty).
    pub miss_bps: u16,
}

/// Clamps an arbitrary unsigned BPS value into `0..=TOTAL_WIN_PROB_BPS`.
#[must_use]
pub const fn clamp_bps(raw: u32) -> u16 {
    if raw > TOTAL_WIN_PROB_BPS as u32 {
        TOTAL_WIN_PROB_BPS
    } else {
        raw as u16
    }
}

/// Computes pure-integer single-draw top-deck odds in basis points (`0..=10_000`).
///
/// Zero floats, zero panics on empty library (`remaining_library == 0`), and
/// clamps `outs > remaining_library` to `100%` (`draw_bps == 10_000, miss_bps == 0`).
#[must_use]
pub const fn compute_top_deck_odds_bps(outs: u32, remaining_library: u32) -> TopDeckOddsBps {
    if remaining_library == 0 {
        return TopDeckOddsBps {
            draw_bps: 0,
            miss_bps: 0,
        };
    }
    let clamped_outs = if outs > remaining_library {
        remaining_library
    } else {
        outs
    };
    let draw_bps =
        (((clamped_outs as u64) * (TOTAL_WIN_PROB_BPS as u64)) / (remaining_library as u64)) as u16;
    let bounded_draw = clamp_bps(draw_bps as u32);
    let miss_bps = TOTAL_WIN_PROB_BPS.saturating_sub(bounded_draw);
    TopDeckOddsBps {
        draw_bps: bounded_draw,
        miss_bps,
    }
}

/// Validates that every win-probability entry is `<= 10_000` BPS and the total sum is `<= 10_000`.
pub fn validate_win_prob_bps_distribution(bps: &[u16]) -> Result<u32, AntiSnipeError> {
    let mut sum: u32 = 0;
    for &entry in bps {
        if entry > TOTAL_WIN_PROB_BPS {
            return Err(AntiSnipeError::BpsEntryOutOfRange { value: entry });
        }
        sum = sum.saturating_add(u32::from(entry));
        if sum > u32::from(TOTAL_WIN_PROB_BPS) {
            return Err(AntiSnipeError::BpsSumExceeded { sum });
        }
    }
    Ok(sum)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: `is_frame_delay_cleared` never clears immature or future frames.
    #[kani::proof]
    fn prove_anti_snipe_blocks_immature_frames() {
        let frame_tick: u64 = kani::any();
        let current_tick: u64 = kani::any();
        let delay: u32 = kani::any();
        let cleared = is_frame_delay_cleared(frame_tick, current_tick, delay);
        if current_tick < frame_tick {
            assert!(!cleared);
        } else if current_tick - frame_tick < u64::from(delay) {
            assert!(!cleared);
        } else {
            assert!(cleared);
        }
    }

    /// Zero-escape proof: top-deck odds and BPS clamp remain strictly bounded within `0..=10_000`.
    #[kani::proof]
    fn prove_top_deck_odds_and_bps_bounded() {
        let outs: u32 = kani::any();
        let remaining: u32 = kani::any();
        let raw: u32 = kani::any();
        let odds = compute_top_deck_odds_bps(outs, remaining);
        assert!(odds.draw_bps <= TOTAL_WIN_PROB_BPS);
        assert!(odds.miss_bps <= TOTAL_WIN_PROB_BPS);
        if remaining == 0 {
            assert_eq!(odds.draw_bps, 0);
            assert_eq!(odds.miss_bps, 0);
        } else {
            assert_eq!(
                u32::from(odds.draw_bps) + u32::from(odds.miss_bps),
                u32::from(TOTAL_WIN_PROB_BPS)
            );
        }
        assert!(clamp_bps(raw) <= TOTAL_WIN_PROB_BPS);
    }
}
