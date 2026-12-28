use ef_loom_concurrency::{
    BackpressureState, DEFAULT_EPOCH_SLOT_COUNT, FENCE_LRU_SLOT_COUNT, MAX_BACKPRESSURE_QUEUE_CAP,
    MAX_EPOCH_SLOT_COUNT, MIN_BACKPRESSURE_QUEUE_CAP, QueueFlowAccounting, QueueFlowError,
    clamp_backpressure_watermarks_pure, clamp_epoch_slot_count_pure, classify_backpressure_pure,
    epoch_slot_index_pure, next_epoch_slot_index_pure, step_dequeue_one_pure, step_enqueue_pure,
};

#[test]
fn backpressure_watermarks_clamp_to_low_le_high_le_cap() {
    let wm_zero = clamp_backpressure_watermarks_pure(10, 5, 0);
    assert_eq!(wm_zero.capacity, MIN_BACKPRESSURE_QUEUE_CAP);
    assert_eq!(wm_zero.high_watermark, MIN_BACKPRESSURE_QUEUE_CAP);
    assert_eq!(wm_zero.low_watermark, MIN_BACKPRESSURE_QUEUE_CAP);

    let wm_huge = clamp_backpressure_watermarks_pure(9_000, 8_000, 99_999);
    assert_eq!(wm_huge.capacity, MAX_BACKPRESSURE_QUEUE_CAP);
    assert_eq!(wm_huge.high_watermark, MAX_BACKPRESSURE_QUEUE_CAP);
    assert_eq!(wm_huge.low_watermark, MAX_BACKPRESSURE_QUEUE_CAP);

    let wm = clamp_backpressure_watermarks_pure(32, 64, 128);
    assert_eq!(
        classify_backpressure_pure(10, wm),
        BackpressureState::Normal
    );
    assert_eq!(
        classify_backpressure_pure(64, wm),
        BackpressureState::Pressured
    );
    assert_eq!(
        classify_backpressure_pure(128, wm),
        BackpressureState::Saturated
    );
}

#[test]
fn epoch_slot_ring_wraparound_stays_in_bounds() {
    assert_eq!(DEFAULT_EPOCH_SLOT_COUNT, FENCE_LRU_SLOT_COUNT);
    assert_eq!(clamp_epoch_slot_count_pure(0), 1);
    assert_eq!(clamp_epoch_slot_count_pure(999), MAX_EPOCH_SLOT_COUNT);

    assert_eq!(epoch_slot_index_pure(u64::MAX, 4), (u64::MAX % 4) as usize);
    assert_eq!(next_epoch_slot_index_pure(3, 4), 0);
    assert_eq!(next_epoch_slot_index_pure(usize::MAX, 4), 0);
}

#[test]
fn queue_flow_accounting_preserves_exact_conservation() {
    let init = QueueFlowAccounting::new_clamped(4);
    assert!(init.is_conserved());
    assert_eq!(step_dequeue_one_pure(init), Err(QueueFlowError::QueueEmpty));

    let (s1, out1) = step_enqueue_pure(init, 6).expect("first enqueue");
    assert_eq!(out1.accepted, 4);
    assert_eq!(out1.dropped, 2);
    assert_eq!(s1.depth, 4);
    assert_eq!(s1.enqueued, 6);
    assert_eq!(s1.dropped, 2);
    assert!(s1.is_conserved());

    let s2 = step_dequeue_one_pure(s1).expect("dequeue one");
    assert_eq!(s2.depth, 3);
    assert_eq!(s2.dequeued, 1);
    assert!(s2.is_conserved());

    let (s3, out2) = step_enqueue_pure(s2, 2).expect("second enqueue");
    assert_eq!(out2.accepted, 1);
    assert_eq!(out2.dropped, 1);
    assert_eq!(s3.enqueued, 8);
    assert_eq!(s3.dequeued, 1);
    assert_eq!(s3.dropped, 3);
    assert_eq!(s3.depth, 4);
    assert!(s3.is_conserved());
}
