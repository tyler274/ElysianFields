use ef_asset_streaming::{
    MAX_IN_FLIGHT_IO_QUEUE_CAP, MAX_STREAMING_BUDGET_BYTES, MAX_TRACKED_MIPS,
    MIN_IN_FLIGHT_IO_QUEUE_CAP, MIN_STREAMING_BUDGET_BYTES, StreamingBoundsError,
    StreamingResidencyBudgetGuard, clamp_io_queue_cap_pure, clamp_mip_target_pure,
    clamp_streaming_budget_bytes_pure, try_reserve_residency_pure,
};

#[test]
fn residency_budget_allocation_eviction_and_fail_closed_overflow() {
    assert_eq!(
        clamp_streaming_budget_bytes_pure(0),
        MIN_STREAMING_BUDGET_BYTES
    );
    assert_eq!(
        clamp_streaming_budget_bytes_pure(u64::MAX),
        MAX_STREAMING_BUDGET_BYTES
    );

    assert_eq!(
        StreamingResidencyBudgetGuard::new(1024, 4, 0, 8),
        Err(StreamingBoundsError::InvalidBudgetBytes { budget_bytes: 1024 })
    );
    assert_eq!(
        StreamingResidencyBudgetGuard::new(MIN_STREAMING_BUDGET_BYTES, 0, 0, 8),
        Err(StreamingBoundsError::InvalidIoQueueCap { cap: 0 })
    );
    assert_eq!(
        StreamingResidencyBudgetGuard::new(MIN_STREAMING_BUDGET_BYTES, 4, 6, 3),
        Err(StreamingBoundsError::InvalidMipRange {
            mip_min: 6,
            mip_max: 3
        })
    );
    assert_eq!(
        StreamingResidencyBudgetGuard::new(MIN_STREAMING_BUDGET_BYTES, 4, 0, MAX_TRACKED_MIPS),
        Err(StreamingBoundsError::InvalidMipRange {
            mip_min: 0,
            mip_max: MAX_TRACKED_MIPS
        })
    );

    let budget = MIN_STREAMING_BUDGET_BYTES;
    let mut guard = StreamingResidencyBudgetGuard::new(budget, 2, 1, 8).expect("valid guard");
    let d0 = guard.digest_u64();

    assert_eq!(
        guard.try_allocate_bytes(0),
        Err(StreamingBoundsError::ZeroAllocationBytes)
    );
    assert_eq!(guard.try_allocate_bytes(700_000), Ok(700_000));
    assert_eq!(guard.headroom_bytes(), budget - 700_000);
    assert_ne!(guard.digest_u64(), d0);

    // Overflow fails closed without mutating resident bytes.
    assert_eq!(
        guard.try_allocate_bytes(500_000),
        Err(StreamingBoundsError::ResidencyOverflow {
            resident_bytes: 700_000,
            requested_bytes: 500_000,
            budget_bytes: budget
        })
    );
    assert_eq!(guard.resident_bytes(), 700_000);

    let (_, evict_needed, admitted) = try_reserve_residency_pure(700_000, budget, 500_000);
    assert!(!admitted);
    assert_eq!(evict_needed, 500_000 - (budget - 700_000));

    // Evicting exact deficit allows the retry to succeed.
    assert_eq!(guard.evict_bytes(evict_needed), Ok(700_000 - evict_needed));
    assert_eq!(guard.try_allocate_bytes(500_000), Ok(budget));
    assert!(guard.is_budget_conserved());

    // Over-eviction fails closed.
    assert_eq!(
        guard.evict_bytes(budget + 1),
        Err(StreamingBoundsError::EvictionUnderflow {
            resident_bytes: budget,
            evict_bytes: budget + 1
        })
    );
}

#[test]
fn mip_clamping_residency_mask_and_io_queue_cap_bounds() {
    assert_eq!(clamp_io_queue_cap_pure(0), MIN_IN_FLIGHT_IO_QUEUE_CAP);
    assert_eq!(clamp_io_queue_cap_pure(99_999), MAX_IN_FLIGHT_IO_QUEUE_CAP);
    assert_eq!(clamp_mip_target_pure(0, 2, 6), 2);
    assert_eq!(clamp_mip_target_pure(99, 2, 6), 6);
    assert_eq!(clamp_mip_target_pure(99, 2, 99), MAX_TRACKED_MIPS - 1);

    let mut guard =
        StreamingResidencyBudgetGuard::new(MIN_STREAMING_BUDGET_BYTES, 2, 2, 6).expect("guard");

    assert_eq!(guard.set_target_mip(0), 2);
    assert_eq!(guard.set_target_mip(10), 6);
    assert!(guard.residency_mask().is_resident(2));
    assert!(guard.residency_mask().is_resident(6));
    assert_eq!(guard.residency_mask().resident_count(), 2);

    assert_eq!(guard.complete_io(), Err(StreamingBoundsError::IoQueueEmpty));
    assert_eq!(guard.enqueue_io(), Ok(1));
    assert_eq!(guard.enqueue_io(), Ok(2));
    assert_eq!(
        guard.enqueue_io(),
        Err(StreamingBoundsError::IoQueueFull {
            in_flight: 2,
            cap: 2
        })
    );
    assert_eq!(guard.complete_io(), Ok(1));
    assert_eq!(guard.complete_io(), Ok(0));
    assert_eq!(guard.complete_io(), Err(StreamingBoundsError::IoQueueEmpty));
    assert!(guard.is_budget_conserved());
}
