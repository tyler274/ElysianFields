//! Integration tests for atomic asset-swap slot reservation bounds,
//! deterministic rollback restoration, and monotonic swap epoch tracking.

use ef_asset_swap_orchestrator::{
    BoundedAssetSwapTable, MAX_SWAP_SLOTS_CAP, SwapBoundsError, SwapSlotCommitOutcome,
    clamp_swap_slot_cap_pure, execute_atomic_swap_pure, release_swap_slot_pure,
    reserve_swap_slot_pure,
};

#[test]
fn slot_cap_bounds_reservation_and_duplicate_handle_rejection() {
    assert_eq!(clamp_swap_slot_cap_pure(0), 1);
    assert_eq!(clamp_swap_slot_cap_pure(999), MAX_SWAP_SLOTS_CAP);
    assert_eq!(
        BoundedAssetSwapTable::new(0),
        Err(SwapBoundsError::InvalidSlotCap {
            cap: 0,
            max: MAX_SWAP_SLOTS_CAP,
        })
    );
    assert_eq!(
        BoundedAssetSwapTable::new(MAX_SWAP_SLOTS_CAP + 1),
        Err(SwapBoundsError::InvalidSlotCap {
            cap: MAX_SWAP_SLOTS_CAP + 1,
            max: MAX_SWAP_SLOTS_CAP,
        })
    );

    let t0 = BoundedAssetSwapTable::new(3).expect("valid table");
    assert_eq!(
        reserve_swap_slot_pure(t0, 3, 100),
        Err(SwapBoundsError::SlotOutOfRange { slot: 3, cap: 3 })
    );
    let t1 = reserve_swap_slot_pure(t0, 0, 100).expect("reserve slot 0");
    assert_eq!(t1.active_slots, 1);
    assert_eq!(
        reserve_swap_slot_pure(t1, 1, 100),
        Err(SwapBoundsError::DuplicateHandle { handle_id: 100 })
    );
    let t2 = reserve_swap_slot_pure(t1, 1, 200).expect("reserve slot 1");
    assert_eq!(t2.active_slots, 2);

    // Release slot 0 cleanly.
    let t3 = release_swap_slot_pure(t2, 0).expect("release slot 0");
    assert_eq!(t3.active_slots, 1);
    assert_eq!(
        release_swap_slot_pure(t3, 0),
        Err(SwapBoundsError::SlotNotReserved { slot: 0 })
    );
}

#[test]
fn atomic_swap_commit_rollback_and_epoch_overflow_fail_closed() {
    let t0 = BoundedAssetSwapTable::new(2).expect("valid table");
    let t1 = reserve_swap_slot_pure(t0, 0, 11).expect("reserve slot 0");
    let t2 = reserve_swap_slot_pure(t1, 1, 22).expect("reserve slot 1");

    // Failed swap rolls back deterministically without losing slot or leaving orphan state.
    let (t3, rb) = execute_atomic_swap_pure(t2, 0, 33, false).expect("rollback ok");
    assert_eq!(
        rb,
        SwapSlotCommitOutcome::RolledBack {
            slot: 0,
            restored_handle: 11,
            failed_handle: 33,
            epoch: 1,
        }
    );
    assert_eq!(t3.active_slots, 2);
    assert_eq!(t3.slots[0].active_handle, 11);
    assert!(t3.slots[0].backup_handle.is_none());
    assert!(!t3.slots[0].swap_pending);
    assert_eq!(t3.rollbacks_total, 1);

    // Duplicate handle on commit fails closed without mutating epoch or slots.
    assert_eq!(
        execute_atomic_swap_pure(t3, 0, 22, true),
        Err(SwapBoundsError::DuplicateHandle { handle_id: 22 })
    );

    // Valid commit advances epoch monotonically and swaps handle atomically.
    let (t4, ok) = execute_atomic_swap_pure(t3, 0, 44, true).expect("commit ok");
    assert_eq!(
        ok,
        SwapSlotCommitOutcome::Committed {
            slot: 0,
            previous_handle: 11,
            active_handle: 44,
            epoch: 2,
        }
    );
    assert_eq!(t4.slots[0].active_handle, 44);
    assert_eq!(t4.slots[1].active_handle, 22);
    assert_eq!(t4.commits_total, 1);

    // Epoch overflow fails closed.
    let maxed = BoundedAssetSwapTable {
        epoch: u64::MAX,
        ..t4
    };
    assert_eq!(
        execute_atomic_swap_pure(maxed, 0, 55, true),
        Err(SwapBoundsError::SwapEpochOverflow)
    );
}
