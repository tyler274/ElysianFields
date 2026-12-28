#![forbid(unsafe_code)]

use ef_loom_concurrency::{
    BackpressureState, LOOM_TOTAL_ASYNC_FUTURE_COUNT, LOOM_TOTAL_MODEL_COUNT,
    MAX_BACKPRESSURE_QUEUE_CAP, MAX_EPOCH_SLOT_COUNT, MIN_BACKPRESSURE_QUEUE_CAP,
    QueueFlowAccounting, QueueFlowError, clamp_backpressure_watermarks_pure,
    clamp_epoch_slot_count_pure, classify_backpressure_pure, epoch_slot_index_pure,
    next_epoch_slot_index_pure, run_loom_concurrency_showcase, step_dequeue_one_pure,
    step_enqueue_pure,
};

#[test]
fn queue_flow_backpressure_watermarks_and_epoch_ring_wrap_hold() {
    let wm = clamp_backpressure_watermarks_pure(999, 500, 0);
    assert_eq!(wm.capacity, MIN_BACKPRESSURE_QUEUE_CAP);
    assert!(wm.low_watermark <= wm.high_watermark && wm.high_watermark <= wm.capacity);

    let wm_hi = clamp_backpressure_watermarks_pure(10, 50, u32::MAX);
    assert_eq!(wm_hi.capacity, MAX_BACKPRESSURE_QUEUE_CAP);
    assert_eq!(
        classify_backpressure_pure(0, wm_hi),
        BackpressureState::Normal
    );
    assert_eq!(
        classify_backpressure_pure(50, wm_hi),
        BackpressureState::Pressured
    );
    assert_eq!(
        classify_backpressure_pure(wm_hi.capacity, wm_hi),
        BackpressureState::Saturated
    );

    assert_eq!(clamp_epoch_slot_count_pure(0), 1);
    assert_eq!(
        clamp_epoch_slot_count_pure(usize::MAX),
        MAX_EPOCH_SLOT_COUNT
    );
    assert_eq!(epoch_slot_index_pure(15, 8), 7);
    assert_eq!(next_epoch_slot_index_pure(7, 8), 0);

    let ledger = QueueFlowAccounting::new_clamped(4);
    assert!(ledger.is_conserved());
    assert_eq!(
        step_dequeue_one_pure(ledger),
        Err(QueueFlowError::QueueEmpty)
    );
    let (full, out) = step_enqueue_pure(ledger, 7).expect("enqueue");
    assert_eq!(out.accepted, 4);
    assert_eq!(out.dropped, 3);
    assert_eq!(out.depth_after, 4);
    assert!(full.is_conserved());
    let drained = step_dequeue_one_pure(full).expect("dequeue");
    assert_eq!(drained.depth, 3);
    assert!(drained.is_conserved());
}

#[test]
fn loom_showcase_invariants_are_deterministic_and_zero_unsafe() {
    let r1 = run_loom_concurrency_showcase();
    let r2 = run_loom_concurrency_showcase();
    assert_eq!(r1, r2);
    assert!(r1.all_invariants_passed);
    assert_eq!(r1.unsafe_blocks, 0);
    const {
        assert!(LOOM_TOTAL_MODEL_COUNT >= 15);
        assert!(LOOM_TOTAL_ASYNC_FUTURE_COUNT >= 10);
    }
    assert!(serde_json::to_string(&r1).expect("json").is_ascii());
}
