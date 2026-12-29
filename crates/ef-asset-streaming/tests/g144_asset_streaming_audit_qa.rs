#![forbid(unsafe_code)]
//! Audit QA tests for `ef-asset-streaming` VRAM residency budgets, mip
//! monotonicity, async I/O queue caps, and digest determinism.

use ef_asset_streaming::{
    MAX_IN_FLIGHT_IO_QUEUE_CAP, MAX_STREAMING_BUDGET_BYTES, MIN_IN_FLIGHT_IO_QUEUE_CAP,
    MIN_STREAMING_BUDGET_BYTES, StreamingBoundsError, StreamingResidencyBudgetGuard,
    clamp_io_queue_cap_pure, clamp_mip_target_pure, clamp_streaming_budget_bytes_pure,
    complete_io_pure, enqueue_io_pure, try_reserve_residency_pure,
};

#[test]
fn residency_budget_mip_clamping_and_io_queue_fail_closed() {
    assert_eq!(
        clamp_streaming_budget_bytes_pure(0),
        MIN_STREAMING_BUDGET_BYTES
    );
    assert_eq!(
        clamp_streaming_budget_bytes_pure(u64::MAX),
        MAX_STREAMING_BUDGET_BYTES
    );
    assert_eq!(clamp_io_queue_cap_pure(0), MIN_IN_FLIGHT_IO_QUEUE_CAP);
    assert_eq!(
        clamp_io_queue_cap_pure(u32::MAX),
        MAX_IN_FLIGHT_IO_QUEUE_CAP
    );
    assert_eq!(clamp_mip_target_pure(99, 1, 5), 5);
    assert_eq!(clamp_mip_target_pure(0, 1, 5), 1);

    let (next, needed, admitted) = try_reserve_residency_pure(80, 100, 30);
    assert!(!admitted);
    assert_eq!(next, 80);
    assert_eq!(needed, 10);

    assert_eq!(enqueue_io_pure(4, 4), (4, false));
    assert_eq!(complete_io_pure(0, 4), (0, false));

    let mut guard =
        StreamingResidencyBudgetGuard::new(MIN_STREAMING_BUDGET_BYTES, 2, 0, 4).expect("guard");
    assert_eq!(
        guard.try_allocate_bytes(0),
        Err(StreamingBoundsError::ZeroAllocationBytes)
    );
    guard
        .try_allocate_bytes(MIN_STREAMING_BUDGET_BYTES)
        .expect("full budget");
    assert!(matches!(
        guard.try_allocate_bytes(1),
        Err(StreamingBoundsError::ResidencyOverflow { .. })
    ));
    assert!(matches!(
        guard.evict_bytes(MIN_STREAMING_BUDGET_BYTES + 1),
        Err(StreamingBoundsError::EvictionUnderflow { .. })
    ));
    guard.evict_bytes(512).expect("partial evict");
    assert_eq!(guard.headroom_bytes(), 512);
    assert!(guard.is_budget_conserved());

    guard.enqueue_io().expect("io 1");
    guard.enqueue_io().expect("io 2");
    assert!(matches!(
        guard.enqueue_io(),
        Err(StreamingBoundsError::IoQueueFull { .. })
    ));
    guard.complete_io().expect("done 1");
    guard.complete_io().expect("done 2");
    assert_eq!(guard.complete_io(), Err(StreamingBoundsError::IoQueueEmpty));

    let digest_a = guard.digest_u64();
    let digest_b = guard.digest_u64();
    assert_eq!(digest_a, digest_b);
}
