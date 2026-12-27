//! Bounded legal-action menu indexing (`0..action_count`), monotonic turn-counter
//! progression with hard ceiling, and bounded replay-log append capping.
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{LegalAction, ReplayEntry};

/// Hard ceiling for turn numbers in an interactive duel session.
pub const MAX_INTERACTIVE_TURN_NUMBER: u32 = 200;

/// Hard ceiling for bounded replay log entries.
pub const MAX_REPLAY_LOG_ENTRIES: usize = 1_024;

/// Default replay log capacity when bounding session history.
pub const DEFAULT_REPLAY_LOG_CAP: usize = 256;

/// Hard ceiling for legal-action menu items presented in one prompt.
pub const MAX_LEGAL_ACTION_MENU_ITEMS: usize = 64;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const INTERACTIVE_DUEL_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by interactive duel turn, action-menu, and replay-log bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractiveBoundsError {
    #[error("action menu is empty")]
    EmptyActionMenu,
    #[error("action index {index} out of bounds for {count} legal actions")]
    ActionIndexOutOfBounds { index: usize, count: usize },
    #[error("turn counter {current_turn} has reached ceiling {max_turn}")]
    TurnCeilingReached { current_turn: u32, max_turn: u32 },
    #[error("replay log cap must be at least 1")]
    ZeroReplayCap,
    #[error("replay log cap {cap} exceeds maximum {max}")]
    ReplayCapTooLarge { cap: usize, max: usize },
}

/// Validates that `requested_idx` lies strictly inside `0..action_count`.
#[must_use]
pub const fn select_legal_action_index_pure(
    requested_idx: usize,
    action_count: usize,
) -> Option<usize> {
    if action_count == 0 || requested_idx >= action_count {
        None
    } else {
        Some(requested_idx)
    }
}

/// Clamps `requested_idx` into `0..action_count`, returning `None` when empty.
#[must_use]
pub const fn clamp_legal_action_index_pure(
    requested_idx: usize,
    action_count: usize,
) -> Option<usize> {
    if action_count == 0 {
        None
    } else if requested_idx >= action_count {
        Some(action_count - 1)
    } else {
        Some(requested_idx)
    }
}

/// Validates and borrows a selected [`LegalAction`] from `actions`.
pub fn validate_action_menu_selection(
    actions: &[LegalAction],
    requested_idx: usize,
) -> Result<&LegalAction, InteractiveBoundsError> {
    if actions.is_empty() {
        return Err(InteractiveBoundsError::EmptyActionMenu);
    }
    let idx = select_legal_action_index_pure(requested_idx, actions.len()).ok_or(
        InteractiveBoundsError::ActionIndexOutOfBounds {
            index: requested_idx,
            count: actions.len(),
        },
    )?;
    Ok(&actions[idx])
}

/// Advances a turn counter by exactly `1` while enforcing `current_turn < max_turn`.
pub const fn advance_turn_monotonic_pure(
    current_turn: u32,
    max_turn: u32,
) -> Result<u32, InteractiveBoundsError> {
    if current_turn >= max_turn {
        return Err(InteractiveBoundsError::TurnCeilingReached {
            current_turn,
            max_turn,
        });
    }
    Ok(current_turn + 1)
}

/// Clamps a turn counter strictly inside `0..=max_turn`.
#[must_use]
pub const fn clamp_turn_number_pure(turn: u32, max_turn: u32) -> u32 {
    if turn <= max_turn { turn } else { max_turn }
}

/// Computes bounded post-append replay log length strictly capped by `cap`.
#[must_use]
pub const fn bounded_replay_len_pure(current_len: usize, cap: usize) -> usize {
    let next = current_len.saturating_add(1);
    if next <= cap { next } else { cap }
}

/// Fixed-cap replay log dropping oldest entries on overflow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedReplayLog {
    pub cap: usize,
    pub entries: Vec<ReplayEntry>,
    pub total_appended: u64,
    pub total_evicted: u64,
}

impl BoundedReplayLog {
    /// Creates a new bounded replay log validating `1..=MAX_REPLAY_LOG_ENTRIES`.
    pub const fn new(cap: usize) -> Result<Self, InteractiveBoundsError> {
        if cap == 0 {
            return Err(InteractiveBoundsError::ZeroReplayCap);
        }
        if cap > MAX_REPLAY_LOG_ENTRIES {
            return Err(InteractiveBoundsError::ReplayCapTooLarge {
                cap,
                max: MAX_REPLAY_LOG_ENTRIES,
            });
        }
        Ok(Self {
            cap,
            entries: Vec::new(),
            total_appended: 0,
            total_evicted: 0,
        })
    }

    /// Appends `entry`, evicting oldest entries if needed so `entries.len() <= cap`.
    pub fn append(&mut self, entry: ReplayEntry) {
        if self.cap == 0 {
            return;
        }
        if self.entries.len() >= self.cap {
            let overflow = self.entries.len() - self.cap + 1;
            let _ = self.entries.drain(0..overflow);
            self.total_evicted = self.total_evicted.saturating_add(overflow as u64);
        }
        self.entries.push(entry);
        self.total_appended = self.total_appended.saturating_add(1);
    }

    /// Returns `true` when `entries.len() <= cap` and `len + evicted == appended`.
    #[must_use]
    pub const fn invariants_hold(&self) -> bool {
        if self.entries.len() > self.cap {
            return false;
        }
        match (self.entries.len() as u64).checked_add(self.total_evicted) {
            Some(total) => total == self.total_appended,
            None => false,
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that action-menu indexing stays strictly within
    /// `0..action_count` (or `None` when empty) and replay length never exceeds `cap`.
    #[kani::proof]
    fn proof_action_menu_and_replay_cap_bounds() {
        let requested: usize = kani::any();
        let count: usize = kani::any();

        let sel = select_legal_action_index_pure(requested, count);
        let clamped = clamp_legal_action_index_pure(requested, count);
        if count == 0 {
            assert!(sel.is_none());
            assert!(clamped.is_none());
        } else {
            if requested < count {
                assert!(sel == Some(requested));
            } else {
                assert!(sel.is_none());
            }
            let c = clamped.unwrap();
            assert!(c < count);
        }

        let len: usize = kani::any();
        let cap: usize = kani::any();
        assert!(bounded_replay_len_pure(len, cap) <= cap);
    }

    /// Proves unconditionally that turn-counter advancement is strictly monotonic,
    /// never overflows, and fails closed at or above `max_turn`.
    #[kani::proof]
    fn proof_turn_counter_monotonic_and_ceiling_safe() {
        let current: u32 = kani::any();
        let max_turn: u32 = kani::any();

        let res = advance_turn_monotonic_pure(current, max_turn);
        if current >= max_turn {
            assert!(res.is_err());
        } else {
            let next = res.unwrap();
            assert!(next == current + 1);
            assert!(next > current);
            assert!(next <= max_turn);
        }

        assert!(clamp_turn_number_pure(current, max_turn) <= max_turn);
    }
}
