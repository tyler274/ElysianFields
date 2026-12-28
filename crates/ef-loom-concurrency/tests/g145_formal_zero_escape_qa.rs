#![forbid(unsafe_code)]
//! G145 zero-unsafe, determinism, epoch-slot, and backpressure QA suite for `ef-loom-concurrency`.

use ef_loom_concurrency::{
    BackpressureState, LOOM_ASYNC_FUTURE_COUNT, LOOM_MODEL_COUNT, LOOM_TOTAL_ASYNC_FUTURE_COUNT,
    LOOM_TOTAL_MODEL_COUNT, MAX_BACKPRESSURE_QUEUE_CAP, MAX_EPOCH_SLOT_COUNT,
    MIN_BACKPRESSURE_QUEUE_CAP, QueueFlowAccounting, QueueFlowError,
    clamp_backpressure_watermarks_pure, clamp_epoch_slot_count_pure, clamp_queue_capacity_pure,
    classify_backpressure_pure, epoch_slot_index_pure, next_epoch_slot_index_pure,
    run_loom_concurrency_showcase, step_dequeue_one_pure, step_enqueue_pure,
};

#[test]
fn g145_loom_showcase_is_deterministic_with_zero_unsafe_blocks() {
    let first = run_loom_concurrency_showcase();
    let second = run_loom_concurrency_showcase();
    assert_eq!(first, second);
    assert!(first.all_invariants_passed);
    assert_eq!(first.unsafe_blocks, 0);
    assert_eq!(first.loom_model_count, LOOM_MODEL_COUNT);
    assert_eq!(first.async_future_test_count, LOOM_ASYNC_FUTURE_COUNT);
    const {
        assert!(LOOM_TOTAL_MODEL_COUNT >= LOOM_MODEL_COUNT);
        assert!(LOOM_TOTAL_ASYNC_FUTURE_COUNT >= LOOM_ASYNC_FUTURE_COUNT);
    }
    assert_ne!(first.digest, 0);
}

#[test]
fn g145_epoch_slot_ring_and_backpressure_watermarks_stay_bounded() {
    assert_eq!(clamp_queue_capacity_pure(0), MIN_BACKPRESSURE_QUEUE_CAP);
    assert_eq!(
        clamp_queue_capacity_pure(u32::MAX),
        MAX_BACKPRESSURE_QUEUE_CAP
    );

    let wm = clamp_backpressure_watermarks_pure(999, 500, 128);
    assert_eq!(wm.capacity, 128);
    assert!(wm.low_watermark <= wm.high_watermark);
    assert!(wm.high_watermark <= wm.capacity);
    assert_eq!(classify_backpressure_pure(0, wm), BackpressureState::Normal);
    assert_eq!(
        classify_backpressure_pure(128, wm),
        BackpressureState::Saturated
    );
    assert_eq!(
        classify_backpressure_pure(u32::MAX, wm),
        BackpressureState::Saturated
    );

    assert_eq!(clamp_epoch_slot_count_pure(0), 1);
    assert_eq!(
        clamp_epoch_slot_count_pure(usize::MAX),
        MAX_EPOCH_SLOT_COUNT
    );
    assert!(epoch_slot_index_pure(u64::MAX, 0) < 1);
    assert!(epoch_slot_index_pure(u64::MAX, usize::MAX) < MAX_EPOCH_SLOT_COUNT);
    assert!(next_epoch_slot_index_pure(usize::MAX, 16) < 16);
}

#[test]
fn g145_queue_flow_accounting_conserves_enqueued_dequeued_dropped() {
    let init = QueueFlowAccounting::new_clamped(4);
    assert!(init.is_conserved());
    assert_eq!(step_dequeue_one_pure(init), Err(QueueFlowError::QueueEmpty));

    let (after_enq, out) = step_enqueue_pure(init, 6).expect("enqueue 6 into cap 4");
    assert_eq!(out.accepted, 4);
    assert_eq!(out.dropped, 2);
    assert_eq!(out.depth_after, 4);
    assert!(after_enq.is_conserved());

    let after_deq = step_dequeue_one_pure(after_enq).expect("dequeue 1");
    assert_eq!(after_deq.depth, 3);
    assert_eq!(after_deq.dequeued, 1);
    assert!(after_deq.is_conserved());

    let maxed = QueueFlowAccounting {
        enqueued: u64::MAX,
        dequeued: u64::MAX,
        dropped: 0,
        depth: 0,
        capacity: 4,
    };
    assert_eq!(
        step_enqueue_pure(maxed, 1),
        Err(QueueFlowError::CounterOverflow)
    );
}
