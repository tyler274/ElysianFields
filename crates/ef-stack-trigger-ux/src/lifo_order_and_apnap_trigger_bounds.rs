//! Strict LIFO stack push/pop bounds and depth ceiling, 4-seat Commander
//! APNAP simultaneous trigger sorting (CR 603.3b / 101.4), and split-second
//! lock enforcement (CR 702.61a).
//!
//! Pure integer, zero floating-point math, zero `unsafe`, zero
//! `HashMap`/`HashSet`, zero wall-clock/RNG access, `wasm32`-clean, and
//! strictly pure ASCII. Reuses `crate::fnv1a_64`.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fnv1a_64;

/// Hard maximum number of spells/abilities permitted on the stack at once.
pub const MAX_STACK_DEPTH: usize = 64;

/// Canonical Commander pod seat count.
pub const COMMANDER_SEAT_COUNT: u8 = 4;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const STACK_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Pure split-second push permission kernel shared with Kani proofs (CR 702.61a).
#[must_use]
pub const fn can_push_under_split_second_pure(
    split_second_active: bool,
    is_mana_ability: bool,
    is_special_action: bool,
) -> bool {
    !split_second_active || is_mana_ability || is_special_action
}

/// Pure stack depth-cap predicate shared with Kani proofs.
#[must_use]
pub const fn can_push_bounded_pure(current_depth: usize, max_depth: usize) -> bool {
    current_depth < max_depth
}

/// Pure APNAP turn-order distance from `active_seat` (`0` = active/bottom,
/// `1..=3` = non-active players pushed above and resolving first).
#[must_use]
pub const fn apnap_seat_distance_pure(active_seat: u8, seat: u8) -> u8 {
    let a = active_seat % COMMANDER_SEAT_COUNT;
    let s = seat % COMMANDER_SEAT_COUNT;
    (s + COMMANDER_SEAT_COUNT - a) % COMMANDER_SEAT_COUNT
}

/// Errors returned by bounded LIFO stack and APNAP trigger helpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum StackBoundsError {
    #[error("stack depth {depth} reached hard ceiling {max}")]
    StackDepthExceeded { depth: usize, max: usize },
    #[error("split-second lock active from object {blocking_object_id}")]
    SplitSecondLocked { blocking_object_id: u64 },
    #[error("cannot resolve from an empty stack")]
    StackEmpty,
    #[error("seat index {seat} out of range (expected 0..{COMMANDER_SEAT_COUNT})")]
    SeatOutOfRange { seat: u8 },
    #[error("duplicate trigger id {trigger_id} in APNAP batch")]
    DuplicateTriggerId { trigger_id: u64 },
}

/// Single stack object tracked by [`BoundedLifoStack`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BoundedStackEntry {
    pub object_id: u64,
    pub controller_seat: u8,
    pub split_second: bool,
    pub is_mana_ability: bool,
    pub is_special_action: bool,
}

/// Bounded LIFO stack enforcing `MAX_STACK_DEPTH` and split-second locking.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedLifoStack {
    entries: Vec<BoundedStackEntry>,
}

impl BoundedLifoStack {
    /// Creates an empty bounded LIFO stack.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Current stack depth.
    #[must_use]
    pub const fn depth(&self) -> usize {
        self.entries.len()
    }

    /// Returns the object ID of the topmost split-second spell/ability, if any.
    #[must_use]
    pub fn split_second_blocker(&self) -> Option<u64> {
        self.entries
            .iter()
            .rev()
            .find(|e| e.split_second)
            .map(|e| e.object_id)
    }

    /// Returns `true` when any split-second object is currently on the stack.
    #[must_use]
    pub fn has_split_second(&self) -> bool {
        self.split_second_blocker().is_some()
    }

    /// Peeks the top entry that would resolve next under strict LIFO order.
    #[must_use]
    pub fn peek_top(&self) -> Option<&BoundedStackEntry> {
        self.entries.last()
    }

    /// Pushes an entry onto the stack, enforcing seat bounds, split-second lock,
    /// and `MAX_STACK_DEPTH`. Mana abilities and special actions bypass the stack.
    ///
    /// # Errors
    ///
    /// Returns [`StackBoundsError`] on invalid seat, split-second lock, or depth overflow.
    pub fn push(&mut self, entry: BoundedStackEntry) -> Result<usize, StackBoundsError> {
        if entry.controller_seat >= COMMANDER_SEAT_COUNT {
            return Err(StackBoundsError::SeatOutOfRange {
                seat: entry.controller_seat,
            });
        }
        if let Some(blocking_object_id) = self.split_second_blocker()
            && !can_push_under_split_second_pure(
                true,
                entry.is_mana_ability,
                entry.is_special_action,
            )
        {
            return Err(StackBoundsError::SplitSecondLocked { blocking_object_id });
        }
        if entry.is_mana_ability || entry.is_special_action {
            return Ok(self.entries.len());
        }
        if !can_push_bounded_pure(self.entries.len(), MAX_STACK_DEPTH) {
            return Err(StackBoundsError::StackDepthExceeded {
                depth: self.entries.len(),
                max: MAX_STACK_DEPTH,
            });
        }
        self.entries.push(entry);
        Ok(self.entries.len())
    }

    /// Pops and returns the topmost stack object in strict LIFO order.
    ///
    /// # Errors
    ///
    /// Returns [`StackBoundsError::StackEmpty`] when the stack has zero entries.
    pub fn pop_resolve(&mut self) -> Result<BoundedStackEntry, StackBoundsError> {
        self.entries.pop().ok_or(StackBoundsError::StackEmpty)
    }

    /// Returns object IDs from bottom (index `0`) to top (last, resolves first).
    #[must_use]
    pub fn push_order_ids(&self) -> Vec<u64> {
        self.entries.iter().map(|e| e.object_id).collect()
    }

    /// Returns object IDs in exact LIFO resolution order (top first).
    #[must_use]
    pub fn resolution_order_ids(&self) -> Vec<u64> {
        self.entries.iter().rev().map(|e| e.object_id).collect()
    }

    /// Computes a deterministic 16-hex digest over stack contents via `crate::fnv1a_64`.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        let mut buf = format!("LIFO-STACK-V1|len={}|", self.entries.len());
        for entry in &self.entries {
            let _ = write!(
                buf,
                "{}:{}:{};",
                entry.object_id,
                entry.controller_seat,
                u8::from(entry.split_second)
            );
        }
        format!("{:016x}", fnv1a_64(buf.as_bytes()))
    }
}

/// Simultaneous triggered ability waiting to be ordered under APNAP rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PendingApnapTrigger {
    pub trigger_id: u64,
    pub controller_seat: u8,
    pub local_order: u16,
}

/// Sorts simultaneous triggers into APNAP **push order** across 4 seats:
/// active player first (bottom of stack, resolves last), furthest non-active
/// player last (top of stack, resolves first).
///
/// # Errors
///
/// Returns [`StackBoundsError`] on out-of-range seats, duplicate IDs, or depth overflow.
pub fn sort_triggers_apnap_push_order(
    active_seat: u8,
    triggers: &[PendingApnapTrigger],
) -> Result<Vec<PendingApnapTrigger>, StackBoundsError> {
    if active_seat >= COMMANDER_SEAT_COUNT {
        return Err(StackBoundsError::SeatOutOfRange { seat: active_seat });
    }
    if triggers.len() > MAX_STACK_DEPTH {
        return Err(StackBoundsError::StackDepthExceeded {
            depth: triggers.len(),
            max: MAX_STACK_DEPTH,
        });
    }
    let mut seen = BTreeSet::new();
    for trig in triggers {
        if trig.controller_seat >= COMMANDER_SEAT_COUNT {
            return Err(StackBoundsError::SeatOutOfRange {
                seat: trig.controller_seat,
            });
        }
        if !seen.insert(trig.trigger_id) {
            return Err(StackBoundsError::DuplicateTriggerId {
                trigger_id: trig.trigger_id,
            });
        }
    }

    let mut ordered = triggers.to_vec();
    ordered.sort_by_key(|t| {
        (
            apnap_seat_distance_pure(active_seat, t.controller_seat),
            t.local_order,
            t.trigger_id,
        )
    });
    Ok(ordered)
}

/// Sorts and pushes simultaneous APNAP triggers onto `stack`, returning push-ordered IDs.
///
/// # Errors
///
/// Returns [`StackBoundsError`] on validation, split-second lock, or stack depth errors.
pub fn push_apnap_triggers_onto_stack(
    stack: &mut BoundedLifoStack,
    active_seat: u8,
    triggers: &[PendingApnapTrigger],
) -> Result<Vec<u64>, StackBoundsError> {
    let ordered = sort_triggers_apnap_push_order(active_seat, triggers)?;
    if stack.depth().saturating_add(ordered.len()) > MAX_STACK_DEPTH {
        return Err(StackBoundsError::StackDepthExceeded {
            depth: stack.depth().saturating_add(ordered.len()),
            max: MAX_STACK_DEPTH,
        });
    }
    let mut pushed = Vec::with_capacity(ordered.len());
    for trig in ordered {
        let _ = stack.push(BoundedStackEntry {
            object_id: trig.trigger_id,
            controller_seat: trig.controller_seat,
            split_second: false,
            is_mana_ability: false,
            is_special_action: false,
        })?;
        pushed.push(trig.trigger_id);
    }
    Ok(pushed)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// active seat always receives APNAP distance `0` (bottom of stack / resolves last),
    /// while every other valid Commander seat receives strictly `1..=3` (resolves first).
    #[kani::proof]
    fn proof_apnap_distance_places_active_player_bottom() {
        let active: u8 = kani::any();
        let other: u8 = kani::any();
        if active < COMMANDER_SEAT_COUNT && other < COMMANDER_SEAT_COUNT {
            let d_self = apnap_seat_distance_pure(active, active);
            let d_other = apnap_seat_distance_pure(active, other);
            assert!(d_self == 0);
            assert!(d_other < COMMANDER_SEAT_COUNT);
            assert!((d_other == 0) == (other == active));
        }
    }

    /// Unconditional proof (zero assumption escapes):
    /// split-second unconditionally blocks non-mana non-special pushes, and
    /// stack depth cap matches `current_depth < MAX_STACK_DEPTH`.
    #[kani::proof]
    fn proof_split_second_and_depth_cap_fail_closed() {
        let split_second: bool = kani::any();
        let is_mana: bool = kani::any();
        let is_special: bool = kani::any();
        let depth: usize = kani::any();

        let allowed = can_push_under_split_second_pure(split_second, is_mana, is_special);
        if split_second && !is_mana && !is_special {
            assert!(!allowed);
        } else {
            assert!(allowed);
        }
        assert!(can_push_bounded_pure(depth, MAX_STACK_DEPTH) == (depth < MAX_STACK_DEPTH));
    }
}
