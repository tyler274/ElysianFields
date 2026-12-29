#![forbid(unsafe_code)]
//! Map-node floor/depth clamping (`0..=MAX_MAP_DEPTH`), screen history back-stack
//! capacity bounds with exact push/pop symmetry, and fail-closed screen transition
//! matrix validation.
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use ef_divergent_roguelike_session::{ACT_COUNT, MAX_REGULAR_FLOORS};
use serde::{Deserialize, Serialize};

use crate::ActiveScreen;

/// Minimum legal map-node depth.
pub const MIN_MAP_DEPTH: u16 = 0;

/// Maximum legal map-node depth across all acts (regular + Start + Boss per act).
pub const MAX_MAP_DEPTH: u16 = (ACT_COUNT * (MAX_REGULAR_FLOORS + 2)) as u16;

/// Minimum allowed screen history back-stack capacity.
pub const MIN_SCREEN_HISTORY_CAP: usize = 1;

/// Default screen history back-stack capacity.
pub const DEFAULT_SCREEN_HISTORY_CAP: usize = 16;

/// Hard upper bound for screen history back-stack capacity.
pub const MAX_SCREEN_HISTORY_CAP: usize = 64;

/// Deterministic error returned when map depth, transitions, or back-stack bounds fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenBoundError {
    /// Map depth exceeded [`MAX_MAP_DEPTH`].
    MapDepthOutOfRange { depth: u16, max_depth: u16 },
    /// Screen transition is disallowed by the transition matrix.
    DisallowedScreenTransition {
        from: ActiveScreen,
        to: ActiveScreen,
    },
    /// History back-stack reached its clamped capacity.
    HistoryStackFull { len: usize, cap: usize },
    /// Attempted to pop from an empty history back-stack.
    HistoryStackEmpty,
}

/// Clamps a map-node depth strictly into `MIN_MAP_DEPTH..=MAX_MAP_DEPTH`.
#[must_use]
pub const fn clamp_map_depth_pure(depth: u16) -> u16 {
    if depth > MAX_MAP_DEPTH {
        MAX_MAP_DEPTH
    } else {
        depth
    }
}

/// Validates that `depth` falls inside `MIN_MAP_DEPTH..=MAX_MAP_DEPTH`.
pub const fn validate_map_depth_pure(depth: u16) -> Result<u16, ScreenBoundError> {
    if depth > MAX_MAP_DEPTH {
        return Err(ScreenBoundError::MapDepthOutOfRange {
            depth,
            max_depth: MAX_MAP_DEPTH,
        });
    }
    Ok(depth)
}

/// Clamps a requested back-stack capacity into
/// `[MIN_SCREEN_HISTORY_CAP, MAX_SCREEN_HISTORY_CAP]`.
#[must_use]
pub const fn clamp_screen_history_cap_pure(requested_cap: usize) -> usize {
    if requested_cap < MIN_SCREEN_HISTORY_CAP {
        MIN_SCREEN_HISTORY_CAP
    } else if requested_cap > MAX_SCREEN_HISTORY_CAP {
        MAX_SCREEN_HISTORY_CAP
    } else {
        requested_cap
    }
}

/// Maps an ordinal rank (`0..=4`) into [`ActiveScreen`].
#[must_use]
pub const fn screen_from_rank_pure(rank: u8) -> Option<ActiveScreen> {
    match rank {
        0 => Some(ActiveScreen::StarMap),
        1 => Some(ActiveScreen::BlessingDraft),
        2 => Some(ActiveScreen::ShopRespite),
        3 => Some(ActiveScreen::Occurrence),
        4 => Some(ActiveScreen::RaccoonRaidHud),
        _ => None,
    }
}

/// Fail-closed screen transition matrix between [`ActiveScreen`] variants.
///
/// - Self-transitions are disallowed.
/// - `StarMap` may enter any other screen.
/// - Every other screen may return directly to `StarMap`.
/// - `BlessingDraft <-> ShopRespite` and `Occurrence -> BlessingDraft` are permitted.
#[must_use]
pub const fn is_screen_transition_allowed_pure(from: ActiveScreen, to: ActiveScreen) -> bool {
    matches!(
        (from, to),
        (
            ActiveScreen::StarMap,
            ActiveScreen::BlessingDraft
                | ActiveScreen::ShopRespite
                | ActiveScreen::Occurrence
                | ActiveScreen::RaccoonRaidHud
        ) | (
            ActiveScreen::BlessingDraft
                | ActiveScreen::ShopRespite
                | ActiveScreen::Occurrence
                | ActiveScreen::RaccoonRaidHud,
            ActiveScreen::StarMap
        ) | (ActiveScreen::BlessingDraft, ActiveScreen::ShopRespite)
            | (ActiveScreen::ShopRespite, ActiveScreen::BlessingDraft)
            | (ActiveScreen::Occurrence, ActiveScreen::BlessingDraft)
    )
}

/// Validates a screen transition against [`is_screen_transition_allowed_pure`].
pub const fn validate_screen_transition_pure(
    from: ActiveScreen,
    to: ActiveScreen,
) -> Result<ActiveScreen, ScreenBoundError> {
    if is_screen_transition_allowed_pure(from, to) {
        Ok(to)
    } else {
        Err(ScreenBoundError::DisallowedScreenTransition { from, to })
    }
}

/// Pure stack-depth transition proving push/pop symmetry within clamped capacity.
pub const fn push_depth_checked_pure(
    depth: usize,
    requested_cap: usize,
) -> Result<usize, ScreenBoundError> {
    let eff_cap = clamp_screen_history_cap_pure(requested_cap);
    if depth >= eff_cap {
        return Err(ScreenBoundError::HistoryStackFull {
            len: depth,
            cap: eff_cap,
        });
    }
    Ok(depth + 1)
}

/// Pure stack-depth pop failing closed on empty depth.
pub const fn pop_depth_checked_pure(depth: usize) -> Result<usize, ScreenBoundError> {
    if depth == 0 {
        return Err(ScreenBoundError::HistoryStackEmpty);
    }
    Ok(depth - 1)
}

/// Bounded screen navigation history preserving exact push/pop symmetry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenHistoryStack {
    cap: usize,
    current: ActiveScreen,
    back_stack: Vec<ActiveScreen>,
}

impl ScreenHistoryStack {
    /// Creates a new bounded history stack rooted at `initial`.
    #[must_use]
    pub fn new_clamped(initial: ActiveScreen, requested_cap: usize) -> Self {
        let cap = clamp_screen_history_cap_pure(requested_cap);
        Self {
            cap,
            current: initial,
            back_stack: Vec::with_capacity(cap),
        }
    }

    /// Clamped maximum depth of the back-stack.
    #[must_use]
    pub const fn cap(&self) -> usize {
        self.cap
    }

    /// Currently active screen.
    #[must_use]
    pub const fn current(&self) -> ActiveScreen {
        self.current
    }

    /// Number of prior screens stored in the back-stack (`<= self.cap()`).
    #[must_use]
    pub fn back_len(&self) -> usize {
        self.back_stack.len()
    }

    /// Validates and pushes `next`, leaving state untouched on any error.
    pub fn push_screen(&mut self, next: ActiveScreen) -> Result<ActiveScreen, ScreenBoundError> {
        let _ = validate_screen_transition_pure(self.current, next)?;
        let _ = push_depth_checked_pure(self.back_stack.len(), self.cap)?;
        self.back_stack.push(self.current);
        self.current = next;
        Ok(self.current)
    }

    /// Pops the most recent screen from the back-stack, restoring it as `current`.
    pub fn pop_screen(&mut self) -> Result<ActiveScreen, ScreenBoundError> {
        let _ = pop_depth_checked_pure(self.back_stack.len())?;
        let Some(prev) = self.back_stack.pop() else {
            return Err(ScreenBoundError::HistoryStackEmpty);
        };
        self.current = prev;
        Ok(self.current)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_map_depth_clamp_and_screen_transition_matrix() {
        let raw_depth: u16 = kani::any();
        let clamped_depth = clamp_map_depth_pure(raw_depth);
        assert!(clamped_depth <= MAX_MAP_DEPTH);
        match validate_map_depth_pure(raw_depth) {
            Ok(d) => assert!(d == raw_depth && d <= MAX_MAP_DEPTH),
            Err(ScreenBoundError::MapDepthOutOfRange { depth, max_depth }) => {
                assert!(depth == raw_depth && max_depth == MAX_MAP_DEPTH);
                assert!(raw_depth > MAX_MAP_DEPTH);
            }
            Err(_) => assert!(false),
        }

        let from_rank: u8 = kani::any();
        let to_rank: u8 = kani::any();
        if let (Some(from), Some(to)) = (
            screen_from_rank_pure(from_rank),
            screen_from_rank_pure(to_rank),
        ) {
            if from_rank == to_rank {
                assert!(!is_screen_transition_allowed_pure(from, to));
            }
            if from_rank == 0 && to_rank != 0 {
                assert!(is_screen_transition_allowed_pure(from, to));
            }
            if from_rank != 0 && to_rank == 0 {
                assert!(is_screen_transition_allowed_pure(from, to));
            }
        }
    }

    #[kani::proof]
    fn kani_screen_history_cap_and_depth_symmetry() {
        let depth: usize = kani::any();
        let requested_cap: usize = kani::any();
        let eff_cap = clamp_screen_history_cap_pure(requested_cap);
        assert!(eff_cap >= MIN_SCREEN_HISTORY_CAP);
        assert!(eff_cap <= MAX_SCREEN_HISTORY_CAP);

        match push_depth_checked_pure(depth, requested_cap) {
            Ok(pushed) => {
                assert!(depth < eff_cap);
                assert!(pushed == depth + 1);
                assert!(pushed <= eff_cap);
                if let Ok(popped) = pop_depth_checked_pure(pushed) {
                    assert!(popped == depth);
                } else {
                    assert!(false);
                }
            }
            Err(ScreenBoundError::HistoryStackFull { len, cap }) => {
                assert!(len == depth && cap == eff_cap && depth >= eff_cap);
            }
            Err(_) => assert!(false),
        }
    }
}
