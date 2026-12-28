//! Pure-integer atomic asset-swap slot reservation bounds, deterministic rollback
//! restoration, and monotonic swap epoch tracking.
//!
//! Zero floats, zero unordered maps, `wasm32`-clean, `#![forbid(unsafe_code)]`,
//! and strictly deterministic.

use serde::{Deserialize, Serialize};

/// Hard stack ceiling on managed atomic asset-swap slots.
pub const MAX_SWAP_SLOTS_CAP: usize = 32;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const SWAP_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Validation error returned by checked atomic asset-swap operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwapBoundsError {
    /// Requested slot cap is outside `1..=MAX_SWAP_SLOTS_CAP`.
    InvalidSlotCap { cap: usize, max: usize },
    /// Slot index is outside `0..table.cap`.
    SlotOutOfRange { slot: usize, cap: usize },
    /// Swap or release targeted a slot that is not currently reserved.
    SlotNotReserved { slot: usize },
    /// Swap attempted to assign a handle already active in another reserved slot.
    DuplicateHandle { handle_id: u64 },
    /// Monotonic swap epoch counter would overflow `u64::MAX`.
    SwapEpochOverflow,
}

/// One fixed slot inside [`BoundedAssetSwapTable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AssetSwapSlot {
    /// Whether this slot currently owns a live asset handle.
    pub reserved: bool,
    /// Current live asset handle committed to this slot.
    pub active_handle: u64,
    /// Transient backup handle held only during an in-flight swap.
    pub backup_handle: Option<u64>,
    /// True while a swap transaction has not finalized (always `false` after commit/rollback).
    pub swap_pending: bool,
    /// Epoch of the last finalized swap on this slot.
    pub last_epoch: u64,
}

/// Finalized result emitted by [`execute_atomic_swap_pure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwapSlotCommitOutcome {
    /// Swap succeeded and atomically switched the slot to `active_handle`.
    Committed {
        slot: usize,
        previous_handle: u64,
        active_handle: u64,
        epoch: u64,
    },
    /// Swap failed and atomically restored `restored_handle` with zero orphan state.
    RolledBack {
        slot: usize,
        restored_handle: u64,
        failed_handle: u64,
        epoch: u64,
    },
}

/// Fixed-capacity atomic asset-swap slot table enforcing `active_slots <= cap`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedAssetSwapTable {
    /// Fixed backing array of managed swap slots.
    pub slots: [AssetSwapSlot; MAX_SWAP_SLOTS_CAP],
    /// Configured active slot ceiling (`1..=32`).
    pub cap: usize,
    /// Current count of reserved active slots (`<= cap`).
    pub active_slots: usize,
    /// Strictly monotonic epoch counter incremented on every finalized swap.
    pub epoch: u64,
    /// Total committed swaps.
    pub commits_total: u64,
    /// Total rolled-back swaps.
    pub rollbacks_total: u64,
}

impl BoundedAssetSwapTable {
    /// Creates a checked empty slot table, rejecting caps outside `1..=32`.
    pub const fn new(cap: usize) -> Result<Self, SwapBoundsError> {
        if cap == 0 || cap > MAX_SWAP_SLOTS_CAP {
            return Err(SwapBoundsError::InvalidSlotCap {
                cap,
                max: MAX_SWAP_SLOTS_CAP,
            });
        }
        Ok(Self::new_clamped(cap))
    }

    /// Creates an empty slot table clamped into `1..=MAX_SWAP_SLOTS_CAP`.
    #[must_use]
    pub const fn new_clamped(cap: usize) -> Self {
        Self {
            slots: [AssetSwapSlot {
                reserved: false,
                active_handle: 0,
                backup_handle: None,
                swap_pending: false,
                last_epoch: 0,
            }; MAX_SWAP_SLOTS_CAP],
            cap: clamp_swap_slot_cap_pure(cap),
            active_slots: 0,
            epoch: 0,
            commits_total: 0,
            rollbacks_total: 0,
        }
    }
}

/// Clamps a requested slot cap strictly into `1..=MAX_SWAP_SLOTS_CAP`.
#[must_use]
pub const fn clamp_swap_slot_cap_pure(raw_cap: usize) -> usize {
    if raw_cap == 0 {
        1
    } else if raw_cap > MAX_SWAP_SLOTS_CAP {
        MAX_SWAP_SLOTS_CAP
    } else {
        raw_cap
    }
}

/// Counts reserved slots inside `0..table.cap`.
#[must_use]
pub const fn count_reserved_slots_pure(table: &BoundedAssetSwapTable) -> usize {
    let cap = clamp_swap_slot_cap_pure(table.cap);
    let mut count: usize = 0;
    let mut i: usize = 0;
    while i < cap {
        if table.slots[i].reserved {
            count += 1;
        }
        i += 1;
    }
    count
}

const fn handle_used_elsewhere(
    table: &BoundedAssetSwapTable,
    skip_slot: usize,
    handle_id: u64,
) -> bool {
    let cap = clamp_swap_slot_cap_pure(table.cap);
    let mut i: usize = 0;
    while i < cap {
        if i != skip_slot && table.slots[i].reserved && table.slots[i].active_handle == handle_id {
            return true;
        }
        i += 1;
    }
    false
}

/// Reserves `slot` with `initial_handle`, rejecting out-of-range slots and duplicate handles.
pub const fn reserve_swap_slot_pure(
    mut table: BoundedAssetSwapTable,
    slot: usize,
    initial_handle: u64,
) -> Result<BoundedAssetSwapTable, SwapBoundsError> {
    let cap = clamp_swap_slot_cap_pure(table.cap);
    table.cap = cap;
    if slot >= cap {
        return Err(SwapBoundsError::SlotOutOfRange { slot, cap });
    }
    if handle_used_elsewhere(&table, slot, initial_handle) {
        return Err(SwapBoundsError::DuplicateHandle {
            handle_id: initial_handle,
        });
    }
    table.slots[slot] = AssetSwapSlot {
        reserved: true,
        active_handle: initial_handle,
        backup_handle: None,
        swap_pending: false,
        last_epoch: table.epoch,
    };
    table.active_slots = count_reserved_slots_pure(&table);
    Ok(table)
}

/// Atomically swaps `slot` to `candidate_handle`, or deterministically rolls back to the
/// previous handle on failure while advancing the monotonic swap epoch.
pub const fn execute_atomic_swap_pure(
    mut table: BoundedAssetSwapTable,
    slot: usize,
    candidate_handle: u64,
    swap_succeeded: bool,
) -> Result<(BoundedAssetSwapTable, SwapSlotCommitOutcome), SwapBoundsError> {
    let cap = clamp_swap_slot_cap_pure(table.cap);
    table.cap = cap;
    if slot >= cap {
        return Err(SwapBoundsError::SlotOutOfRange { slot, cap });
    }
    if !table.slots[slot].reserved {
        return Err(SwapBoundsError::SlotNotReserved { slot });
    }
    let Some(next_epoch) = table.epoch.checked_add(1) else {
        return Err(SwapBoundsError::SwapEpochOverflow);
    };

    let previous_handle = table.slots[slot].active_handle;
    if swap_succeeded {
        if handle_used_elsewhere(&table, slot, candidate_handle) {
            return Err(SwapBoundsError::DuplicateHandle {
                handle_id: candidate_handle,
            });
        }
        table.slots[slot] = AssetSwapSlot {
            reserved: true,
            active_handle: candidate_handle,
            backup_handle: None,
            swap_pending: false,
            last_epoch: next_epoch,
        };
        table.epoch = next_epoch;
        table.commits_total = table.commits_total.saturating_add(1);
        table.active_slots = count_reserved_slots_pure(&table);
        Ok((
            table,
            SwapSlotCommitOutcome::Committed {
                slot,
                previous_handle,
                active_handle: candidate_handle,
                epoch: next_epoch,
            },
        ))
    } else {
        table.slots[slot] = AssetSwapSlot {
            reserved: true,
            active_handle: previous_handle,
            backup_handle: None,
            swap_pending: false,
            last_epoch: next_epoch,
        };
        table.epoch = next_epoch;
        table.rollbacks_total = table.rollbacks_total.saturating_add(1);
        table.active_slots = count_reserved_slots_pure(&table);
        Ok((
            table,
            SwapSlotCommitOutcome::RolledBack {
                slot,
                restored_handle: previous_handle,
                failed_handle: candidate_handle,
                epoch: next_epoch,
            },
        ))
    }
}

/// Releases a reserved slot cleanly, decrementing `active_slots`.
pub const fn release_swap_slot_pure(
    mut table: BoundedAssetSwapTable,
    slot: usize,
) -> Result<BoundedAssetSwapTable, SwapBoundsError> {
    let cap = clamp_swap_slot_cap_pure(table.cap);
    table.cap = cap;
    if slot >= cap {
        return Err(SwapBoundsError::SlotOutOfRange { slot, cap });
    }
    if !table.slots[slot].reserved {
        return Err(SwapBoundsError::SlotNotReserved { slot });
    }
    table.slots[slot] = AssetSwapSlot {
        reserved: false,
        active_handle: 0,
        backup_handle: None,
        swap_pending: false,
        last_epoch: table.epoch,
    };
    table.active_slots = count_reserved_slots_pure(&table);
    Ok(table)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_swap_slot_cap_and_atomic_rollback_restores() {
        let initial_handle: u64 = kani::any();
        let candidate_handle: u64 = kani::any();
        let raw_cap: usize = kani::any();

        let t0 = BoundedAssetSwapTable::new_clamped(raw_cap);
        assert!(t0.cap >= 1 && t0.cap <= MAX_SWAP_SLOTS_CAP);
        assert!(t0.active_slots <= t0.cap);

        let t1 = reserve_swap_slot_pure(t0, 0, initial_handle).unwrap();
        assert!(t1.active_slots == 1);
        assert!(t1.slots[0].active_handle == initial_handle);

        let (t2, outcome) = execute_atomic_swap_pure(t1, 0, candidate_handle, false).unwrap();
        assert!(t2.active_slots == 1);
        assert!(t2.epoch == t1.epoch + 1);
        assert!(t2.slots[0].reserved);
        assert!(t2.slots[0].active_handle == initial_handle);
        assert!(t2.slots[0].backup_handle.is_none());
        assert!(!t2.slots[0].swap_pending);
        assert!(matches!(outcome, SwapSlotCommitOutcome::RolledBack { .. }));
    }

    #[kani::proof]
    fn kani_swap_commit_preserves_distinct_handles_and_epoch() {
        let h0: u64 = kani::any();
        let h1: u64 = kani::any();
        let h_new: u64 = kani::any();

        let t0 = BoundedAssetSwapTable::new_clamped(4);
        let t1 = reserve_swap_slot_pure(t0, 0, h0).unwrap();
        if h1 == h0 {
            assert!(matches!(
                reserve_swap_slot_pure(t1, 1, h1),
                Err(SwapBoundsError::DuplicateHandle { .. })
            ));
            return;
        }
        let t2 = reserve_swap_slot_pure(t1, 1, h1).unwrap();
        assert!(t2.active_slots == 2);

        if h_new == h1 {
            assert!(matches!(
                execute_atomic_swap_pure(t2, 0, h_new, true),
                Err(SwapBoundsError::DuplicateHandle { .. })
            ));
        } else {
            let (t3, outcome) = execute_atomic_swap_pure(t2, 0, h_new, true).unwrap();
            assert!(t3.epoch == t2.epoch + 1);
            assert!(t3.active_slots == 2);
            assert!(t3.slots[0].active_handle == h_new);
            assert!(t3.slots[1].active_handle == h1);
            assert!(matches!(outcome, SwapSlotCommitOutcome::Committed { .. }));
            let t4 = release_swap_slot_pure(t3, 0).unwrap();
            assert!(t4.active_slots == 1);
        }
    }
}
