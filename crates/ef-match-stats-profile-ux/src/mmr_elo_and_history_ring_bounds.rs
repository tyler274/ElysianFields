//! Pure-integer Elo/MMR rating bounds and overflow-safe update deltas,
//! safe zero-games win-rate basis-point (`0..=10_000`) calculation, and a
//! bounded Commander match history ring buffer.
//!
//! Zero-Bevy, `#![forbid(unsafe_code)]`, pure integer, zero floats, zero
//! `HashMap`/`HashSet`/`std::time`/`rand`, `wasm32`-clean, and pure ASCII.
//! Reuses `crate::commander_ratings_and_trophies`, `crate::rate_bps`, and
//! `crate::Fnv1a` (zero new local hash helpers).

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::commander_ratings_and_trophies::{
    DEFAULT_POD_K_FACTOR, DEFAULT_POD_RATING, MAX_POD_K_FACTOR, MAX_POD_RATING, MIN_POD_RATING,
    clamp_pod_rating, pairwise_expected_bps,
};
use crate::{BPS_SCALE, Fnv1a, rate_bps};

/// Minimum permitted capacity for [`CommanderMatchHistoryRing`].
pub const MIN_HISTORY_RING_LEN: usize = 1;

/// Maximum permitted capacity for [`CommanderMatchHistoryRing`].
pub const MAX_HISTORY_RING_LEN: usize = 64;

/// Maximum absolute Elo/MMR delta permitted in a single match update.
pub const MAX_ELO_DELTA: i32 = MAX_POD_K_FACTOR as i32;

/// Validation failures returned by bounded history ring entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum HistoryRingError {
    #[error("invalid pod_size {pod_size}: must be in 2..=4")]
    InvalidPodSize { pod_size: u8 },
    #[error("invalid placement {placement} for pod_size {pod_size}")]
    InvalidPlacement { placement: u8, pod_size: u8 },
}

/// Computes an overflow-safe integer Elo/MMR delta clamped to `[-MAX_ELO_DELTA, MAX_ELO_DELTA]`.
#[must_use]
pub fn compute_elo_delta_pure(rating: u32, opponent_rating: u32, won: bool, k_factor: u16) -> i32 {
    let r = clamp_pod_rating(rating);
    let opp = clamp_pod_rating(opponent_rating);
    let k = if k_factor > MAX_POD_K_FACTOR {
        MAX_POD_K_FACTOR
    } else {
        k_factor
    };
    let expected_bps = i64::from(pairwise_expected_bps(r, opp));
    let actual_bps = if won { BPS_SCALE as i64 } else { 0_i64 };
    let raw_delta = (i64::from(k) * (actual_bps - expected_bps)) / (BPS_SCALE as i64);
    raw_delta.clamp(-i64::from(MAX_ELO_DELTA), i64::from(MAX_ELO_DELTA)) as i32
}

/// Applies an overflow-safe Elo/MMR update, returning `(new_rating, applied_delta)`
/// with `new_rating` strictly inside `[MIN_POD_RATING, MAX_POD_RATING]`.
#[must_use]
pub fn apply_bounded_elo_update_pure(
    rating: u32,
    opponent_rating: u32,
    won: bool,
    k_factor: u16,
) -> (u32, i32) {
    let clamped = clamp_pod_rating(rating);
    let delta = compute_elo_delta_pure(clamped, opponent_rating, won, k_factor);
    let raw_next = i64::from(clamped) + i64::from(delta);
    let next_u32 = raw_next.clamp(i64::from(MIN_POD_RATING), i64::from(MAX_POD_RATING)) as u32;
    (clamp_pod_rating(next_u32), delta)
}

/// Safe pure-integer win-rate in basis points (`0..=10_000`).
/// Returns `0` when `total_games == 0` and clamps `wins <= total_games`.
#[must_use]
pub const fn win_rate_bps_safe_pure(wins: u32, total_games: u32) -> u32 {
    if total_games == 0 {
        return 0;
    }
    let eff_wins = if wins > total_games {
        total_games
    } else {
        wins
    };
    rate_bps(eff_wins, total_games)
}

/// Clamps raw ring capacity into `1..=64`.
#[must_use]
pub const fn clamp_history_ring_capacity(raw_capacity: usize) -> usize {
    if raw_capacity < MIN_HISTORY_RING_LEN {
        MIN_HISTORY_RING_LEN
    } else if raw_capacity > MAX_HISTORY_RING_LEN {
        MAX_HISTORY_RING_LEN
    } else {
        raw_capacity
    }
}

/// Single compact Commander match entry stored inside [`CommanderMatchHistoryRing`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryRingEntry {
    pub match_id: u64,
    pub pod_size: u8,
    pub placement: u8,
    pub rating_after: u32,
    pub won: bool,
}

/// Bounded FIFO ring buffer of recent Commander matches with deterministic stats and digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderMatchHistoryRing {
    capacity: usize,
    entries: VecDeque<HistoryRingEntry>,
    current_rating: u32,
    lifetime_games: u32,
    lifetime_wins: u32,
}

impl Default for CommanderMatchHistoryRing {
    fn default() -> Self {
        Self::new(MAX_HISTORY_RING_LEN, DEFAULT_POD_RATING)
    }
}

impl CommanderMatchHistoryRing {
    /// Creates an empty ring with capacity clamped to `1..=64` and clamped starting rating.
    #[must_use]
    pub fn new(raw_capacity: usize, initial_rating: u32) -> Self {
        let capacity = clamp_history_ring_capacity(raw_capacity);
        Self {
            capacity,
            entries: VecDeque::with_capacity(capacity),
            current_rating: clamp_pod_rating(initial_rating),
            lifetime_games: 0,
            lifetime_wins: 0,
        }
    }

    /// Configured ring capacity (`1..=64`).
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Number of retained entries (`<= capacity`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when zero entries are retained.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Current clamped Elo/MMR rating.
    #[must_use]
    pub const fn current_rating(&self) -> u32 {
        self.current_rating
    }

    /// Lifetime win-rate in basis points (`0..=10_000`, `0` when zero games played).
    #[must_use]
    pub const fn lifetime_win_rate_bps(&self) -> u32 {
        win_rate_bps_safe_pure(self.lifetime_wins, self.lifetime_games)
    }

    /// Recent-window win-rate over currently retained ring entries (`0..=10_000` bps).
    #[must_use]
    pub fn recent_win_rate_bps(&self) -> u32 {
        let total = u32::try_from(self.entries.len()).unwrap_or(u32::MAX);
        let wins = u32::try_from(self.entries.iter().filter(|e| e.won).count()).unwrap_or(u32::MAX);
        win_rate_bps_safe_pure(wins, total)
    }

    /// Records a validated Commander match, updates rating with `DEFAULT_POD_K_FACTOR`,
    /// and evicts the oldest entry when full.
    ///
    /// # Errors
    ///
    /// Rejects `pod_size` outside `2..=4` or `placement` outside `1..=pod_size`.
    pub fn record_match(
        &mut self,
        match_id: u64,
        pod_size: u8,
        placement: u8,
        opponent_avg_rating: u32,
    ) -> Result<HistoryRingEntry, HistoryRingError> {
        if !(2..=4).contains(&pod_size) {
            return Err(HistoryRingError::InvalidPodSize { pod_size });
        }
        if placement < 1 || placement > pod_size {
            return Err(HistoryRingError::InvalidPlacement {
                placement,
                pod_size,
            });
        }
        let won = placement == 1;
        let (next_rating, _) = apply_bounded_elo_update_pure(
            self.current_rating,
            opponent_avg_rating,
            won,
            DEFAULT_POD_K_FACTOR,
        );
        self.current_rating = next_rating;
        self.lifetime_games = self.lifetime_games.saturating_add(1);
        if won {
            self.lifetime_wins = self.lifetime_wins.saturating_add(1);
        }

        let entry = HistoryRingEntry {
            match_id,
            pod_size,
            placement,
            rating_after: next_rating,
            won,
        };
        if self.entries.len() == self.capacity {
            let _ = self.entries.pop_front();
        }
        self.entries.push_back(entry);
        Ok(entry)
    }

    /// Iterates retained entries from oldest to newest.
    pub fn iter(&self) -> impl Iterator<Item = &HistoryRingEntry> {
        self.entries.iter()
    }

    /// Computes a deterministic 64-bit digest reusing `crate::Fnv1a`.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut h = Fnv1a::new();
        h.write_u64(self.capacity as u64);
        h.write_u32(self.current_rating);
        h.write_u32(self.lifetime_games);
        h.write_u32(self.lifetime_wins);
        h.write_u64(self.entries.len() as u64);
        for e in &self.entries {
            h.write_u64(e.match_id);
            h.write_u8(e.pod_size);
            h.write_u8(e.placement);
            h.write_u32(e.rating_after);
            h.write_u8(u8::from(e.won));
        }
        h.finish()
    }
}

/// Pure helper confirming rating bounds invariant (used by tests and Kani).
#[must_use]
pub const fn is_rating_in_bounds_pure(rating: u32) -> bool {
    rating >= MIN_POD_RATING && rating <= MAX_POD_RATING
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_elo_update_clamped_and_delta_bounded() {
        let r: u32 = kani::any();
        let opp: u32 = kani::any();
        let won: bool = kani::any();
        let k: u16 = kani::any();

        let (next, delta) = apply_bounded_elo_update_pure(r, opp, won, k);
        assert!(is_rating_in_bounds_pure(next));
        assert!(delta >= -MAX_ELO_DELTA && delta <= MAX_ELO_DELTA);
    }

    #[kani::proof]
    fn kani_win_rate_bps_safe_zero_and_bounded() {
        let wins: u32 = kani::any();
        let total: u32 = kani::any();
        let bps = win_rate_bps_safe_pure(wins, total);
        if total == 0 {
            assert_eq!(bps, 0);
        } else {
            assert!(bps <= (BPS_SCALE as u32));
        }
        let cap: usize = kani::any();
        let clamped = clamp_history_ring_capacity(cap);
        assert!(clamped >= MIN_HISTORY_RING_LEN && clamped <= MAX_HISTORY_RING_LEN);
    }
}
