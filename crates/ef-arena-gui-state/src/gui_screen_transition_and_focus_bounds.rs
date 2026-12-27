//! Bounded navigation history stack depth, modal overlay mutual-exclusion
//! invariants, and deterministic keyboard focus-ring index wraparound.
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::view::ArenaScreen;

/// Hard ceiling for bounded navigation history depth.
pub const MAX_NAV_HISTORY_CAP: usize = 32;

/// Default navigation history depth cap.
pub const DEFAULT_NAV_HISTORY_CAP: usize = 16;

/// Valid 5-bit mask covering all non-empty [`GuiModalKind`] variants.
pub const VALID_MODAL_MASK: u8 = 0b1_1111;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const ARENA_GUI_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by GUI navigation, modal, and focus-ring bounds guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuiBoundsError {
    #[error("navigation history cap must be at least 1")]
    ZeroHistoryCap,
    #[error("navigation history cap {cap} exceeds maximum {max}")]
    HistoryCapTooLarge { cap: usize, max: usize },
    #[error("focus ring contains zero items")]
    ZeroFocusItems,
    #[error("modal mask 0x{mask:02x} violates mutual exclusion")]
    ModalMutexViolation { mask: u8 },
}

/// Top-level modal overlay slots enforcing mutual exclusion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuiModalKind {
    #[default]
    None,
    Mulligan,
    Settings,
    Inspector,
    DeckPicker,
    MatchSummary,
}

/// Returns the single-bit mask associated with `modal` (`0` for `None`).
#[must_use]
pub const fn modal_bit_pure(modal: GuiModalKind) -> u8 {
    match modal {
        GuiModalKind::None => 0,
        GuiModalKind::Mulligan => 1 << 0,
        GuiModalKind::Settings => 1 << 1,
        GuiModalKind::Inspector => 1 << 2,
        GuiModalKind::DeckPicker => 1 << 3,
        GuiModalKind::MatchSummary => 1 << 4,
    }
}

/// Returns `true` when `active_mask` uses only valid modal bits and has at most one active modal.
#[must_use]
pub const fn is_modal_mask_exclusive_pure(active_mask: u8) -> bool {
    (active_mask & !VALID_MODAL_MASK) == 0 && active_mask.count_ones() <= 1
}

/// Replaces any previous active modal bit with strictly `next`, enforcing mutual exclusion.
#[must_use]
pub const fn transition_modal_exclusive_pure(_current_mask: u8, next: GuiModalKind) -> u8 {
    modal_bit_pure(next)
}

/// Computes the post-push stack length bounded strictly by `cap`.
#[must_use]
pub const fn bounded_push_len_pure(len: usize, cap: usize) -> usize {
    let next = len.saturating_add(1);
    if next <= cap { next } else { cap }
}

/// Steps a keyboard focus-ring index forward or backward with deterministic wraparound.
///
/// Returns `None` when `item_count == 0`, and otherwise always returns `Some(idx)`
/// strictly inside `0..item_count` with zero overflow.
#[must_use]
pub const fn focus_ring_step_pure(
    current_idx: usize,
    item_count: usize,
    forward: bool,
) -> Option<usize> {
    if item_count == 0 {
        return None;
    }
    let curr = current_idx % item_count;
    if forward {
        if curr == item_count - 1 {
            Some(0)
        } else {
            Some(curr + 1)
        }
    } else if curr == 0 {
        Some(item_count - 1)
    } else {
        Some(curr - 1)
    }
}

/// Checked variant of [`focus_ring_step_pure`] returning [`GuiBoundsError::ZeroFocusItems`]
/// on an empty focus ring.
pub const fn focus_ring_step_checked(
    current_idx: usize,
    item_count: usize,
    forward: bool,
) -> Result<usize, GuiBoundsError> {
    match focus_ring_step_pure(current_idx, item_count, forward) {
        Some(next) => Ok(next),
        None => Err(GuiBoundsError::ZeroFocusItems),
    }
}

/// Bounded screen navigation history stack enforcing `back_stack.len() <= max_depth`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedNavHistory {
    pub current: ArenaScreen,
    pub back_stack: Vec<ArenaScreen>,
    pub max_depth: usize,
}

impl BoundedNavHistory {
    /// Creates a new bounded navigation history validating `1..=MAX_NAV_HISTORY_CAP`.
    pub const fn new(initial: ArenaScreen, max_depth: usize) -> Result<Self, GuiBoundsError> {
        if max_depth == 0 {
            return Err(GuiBoundsError::ZeroHistoryCap);
        }
        if max_depth > MAX_NAV_HISTORY_CAP {
            return Err(GuiBoundsError::HistoryCapTooLarge {
                cap: max_depth,
                max: MAX_NAV_HISTORY_CAP,
            });
        }
        Ok(Self {
            current: initial,
            back_stack: Vec::new(),
            max_depth,
        })
    }

    /// Navigates to `next`, recording `current` on the bounded back stack when changed.
    ///
    /// When the back stack is already full, the oldest entry is evicted so length stays
    /// strictly bounded by `max_depth`.
    pub fn navigate_to(&mut self, next: ArenaScreen) {
        if self.max_depth == 0 || next == self.current {
            return;
        }
        if self.back_stack.len() >= self.max_depth {
            let overflow = self.back_stack.len() - self.max_depth + 1;
            let _ = self.back_stack.drain(0..overflow);
        }
        self.back_stack.push(self.current);
        self.current = next;
    }

    /// Pops the previous screen from the back stack and restores it as `current`.
    pub fn go_back(&mut self) -> Option<ArenaScreen> {
        let prev = self.back_stack.pop()?;
        self.current = prev;
        Some(prev)
    }

    /// Returns `true` when the navigation history invariant (`len <= max_depth`) holds.
    #[must_use]
    pub const fn is_within_cap(&self) -> bool {
        self.back_stack.len() <= self.max_depth
    }
}

/// Mutual-exclusion modal state tracking both typed variant and validated bitmask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GuiModalMutexState {
    active: GuiModalKind,
    active_mask: u8,
}

impl GuiModalMutexState {
    /// Creates a new state with no active modal overlay.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            active: GuiModalKind::None,
            active_mask: 0,
        }
    }

    /// Opens `modal`, automatically replacing any previously active modal overlay.
    pub const fn open(&mut self, modal: GuiModalKind) {
        self.active_mask = transition_modal_exclusive_pure(self.active_mask, modal);
        self.active = modal;
    }

    /// Closes any active modal overlay.
    pub const fn close(&mut self) {
        self.active_mask = 0;
        self.active = GuiModalKind::None;
    }

    /// Returns the currently active modal overlay.
    #[must_use]
    pub const fn active(&self) -> GuiModalKind {
        self.active
    }

    /// Validates that the tracked bitmask obeys mutual exclusion.
    pub const fn validate_exclusive(&self) -> Result<(), GuiBoundsError> {
        if !is_modal_mask_exclusive_pure(self.active_mask) {
            return Err(GuiBoundsError::ModalMutexViolation {
                mask: self.active_mask,
            });
        }
        Ok(())
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that keyboard focus-ring stepping never panics or
    /// overflows, returns `None` on empty rings, and always stays in `0..item_count`.
    #[kani::proof]
    fn proof_focus_ring_wraparound_in_bounds() {
        let current_idx: usize = kani::any();
        let item_count: usize = kani::any();
        let forward: bool = kani::any();

        let next = focus_ring_step_pure(current_idx, item_count, forward);
        if item_count == 0 {
            assert!(next.is_none());
        } else {
            let idx = next.unwrap();
            assert!(idx < item_count);
            let roundtrip = focus_ring_step_pure(idx, item_count, !forward);
            assert!(roundtrip == Some(current_idx % item_count));
        }
    }

    /// Proves unconditionally that modal transitions strictly preserve mutual
    /// exclusion and that bounded push lengths never exceed their configured cap.
    #[kani::proof]
    fn proof_modal_mutual_exclusion_and_history_cap() {
        let current_mask: u8 = kani::any();
        let modal_idx: u8 = kani::any();
        let next_modal = match modal_idx % 6 {
            0 => GuiModalKind::None,
            1 => GuiModalKind::Mulligan,
            2 => GuiModalKind::Settings,
            3 => GuiModalKind::Inspector,
            4 => GuiModalKind::DeckPicker,
            _ => GuiModalKind::MatchSummary,
        };
        let next_mask = transition_modal_exclusive_pure(current_mask, next_modal);
        assert!(is_modal_mask_exclusive_pure(next_mask));

        let len: usize = kani::any();
        let cap: usize = kani::any();
        assert!(bounded_push_len_pure(len, cap) <= cap);
    }
}
