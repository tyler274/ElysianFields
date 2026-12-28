#![forbid(unsafe_code)]

use ef_asset_streaming::{
    MAX_IN_FLIGHT_IO_QUEUE_CAP, MAX_STREAMING_BUDGET_BYTES, MAX_TRACKED_MIPS,
    MIN_IN_FLIGHT_IO_QUEUE_CAP, MIN_STREAMING_BUDGET_BYTES, StreamingBoundsError,
    StreamingResidencyBudgetGuard, clamp_io_queue_cap_pure, clamp_mip_target_pure,
    clamp_streaming_budget_bytes_pure, complete_io_pure, enqueue_io_pure,
    try_reserve_residency_pure,
};

#[test]
fn g143_streaming_pure_clamps_and_queue_bounds() {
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
    assert_eq!(clamp_mip_target_pure(255, 1, 255), MAX_TRACKED_MIPS - 1);
    assert_eq!(clamp_mip_target_pure(0, 5, 2), 2);

    assert_eq!(try_reserve_residency_pure(100, 150, 50), (150, 0, true));
    assert_eq!(try_reserve_residency_pure(100, 150, 80), (100, 30, false));
    assert_eq!(try_reserve_residency_pure(200, 150, 10), (150, 10, false));

    assert_eq!(enqueue_io_pure(3, 4), (4, true));
    assert_eq!(enqueue_io_pure(4, 4), (4, false));
    assert_eq!(complete_io_pure(0, 4), (0, false));
    assert_eq!(complete_io_pure(2, 4), (1, true));
}

#[test]
fn g143_residency_budget_guard_fail_closed_and_serde_tamper() {
    assert!(matches!(
        StreamingResidencyBudgetGuard::new(100, 4, 0, 3),
        Err(StreamingBoundsError::InvalidBudgetBytes { .. })
    ));
    assert!(matches!(
        StreamingResidencyBudgetGuard::new(MIN_STREAMING_BUDGET_BYTES, 0, 0, 3),
        Err(StreamingBoundsError::InvalidIoQueueCap { .. })
    ));
    assert!(matches!(
        StreamingResidencyBudgetGuard::new(MIN_STREAMING_BUDGET_BYTES, 4, 5, 2),
        Err(StreamingBoundsError::InvalidMipRange { .. })
    ));

    let mut guard = StreamingResidencyBudgetGuard::new(MIN_STREAMING_BUDGET_BYTES * 2, 4, 0, 3)
        .expect("valid guard");
    assert!(guard.is_budget_conserved());
    assert!(matches!(
        guard.try_allocate_bytes(0),
        Err(StreamingBoundsError::ZeroAllocationBytes)
    ));
    let _ = guard
        .try_allocate_bytes(MIN_STREAMING_BUDGET_BYTES)
        .expect("allocate 1 MiB");
    assert!(matches!(
        guard.try_allocate_bytes(MIN_STREAMING_BUDGET_BYTES + 1),
        Err(StreamingBoundsError::ResidencyOverflow { .. })
    ));
    assert_eq!(guard.resident_bytes(), MIN_STREAMING_BUDGET_BYTES);
    assert!(matches!(
        guard.evict_bytes(MIN_STREAMING_BUDGET_BYTES + 1),
        Err(StreamingBoundsError::EvictionUnderflow { .. })
    ));
    let _ = guard
        .evict_bytes(MIN_STREAMING_BUDGET_BYTES)
        .expect("evict 1 MiB");
    assert_eq!(guard.resident_bytes(), 0);
    assert!(guard.is_budget_conserved());

    // Tampered deserialized JSON violating resident_bytes <= budget_bytes must fail closed.
    let json = serde_json::to_string(&guard).expect("serialize");
    let mut val: serde_json::Value = serde_json::from_str(&json).expect("parse");
    val["resident_bytes"] = serde_json::json!(MAX_STREAMING_BUDGET_BYTES);
    assert!(serde_json::from_value::<StreamingResidencyBudgetGuard>(val).is_err());
}
