#![forbid(unsafe_code)]

use ef_loom_concurrency::{
    AssetResidencySlot, BackpressureState, DualTlasSwap, FENCE_LRU_SLOT_COUNT, FencePinnedLruCache,
    GpuFrameRing, GpuFrameSlot, GpuHandoffError, LOOM_TOTAL_ASYNC_FUTURE_COUNT,
    LOOM_TOTAL_MODEL_COUNT, MAX_BACKPRESSURE_QUEUE_CAP, MAX_EPOCH_SLOT_COUNT,
    MIN_BACKPRESSURE_QUEUE_CAP, NetHandoffError, QueueFlowAccounting, QueueFlowError, SeatCommand,
    SeatCommandQueue, UiArbiterError, UiMode, UiModeArbiter, clamp_backpressure_watermarks_pure,
    clamp_epoch_slot_count_pure, classify_backpressure_pure, epoch_slot_index_pure,
    next_epoch_slot_index_pure, run_loom_concurrency_showcase, step_dequeue_one_pure,
    step_enqueue_pure,
};

#[test]
fn bounded_queue_flow_overflow_watermarks_and_epoch_ring_invariants() {
    let wm_floor = clamp_backpressure_watermarks_pure(50, 20, 0);
    assert_eq!(wm_floor.capacity, MIN_BACKPRESSURE_QUEUE_CAP);
    assert_eq!(wm_floor.low_watermark, MIN_BACKPRESSURE_QUEUE_CAP);
    assert_eq!(wm_floor.high_watermark, MIN_BACKPRESSURE_QUEUE_CAP);

    let wm_cap = clamp_backpressure_watermarks_pure(u32::MAX, u32::MAX, u32::MAX);
    assert_eq!(wm_cap.capacity, MAX_BACKPRESSURE_QUEUE_CAP);
    assert_eq!(wm_cap.high_watermark, MAX_BACKPRESSURE_QUEUE_CAP);
    assert_eq!(wm_cap.low_watermark, MAX_BACKPRESSURE_QUEUE_CAP);

    let wm = clamp_backpressure_watermarks_pure(2, 4, 6);
    assert_eq!(classify_backpressure_pure(0, wm), BackpressureState::Normal);
    assert_eq!(classify_backpressure_pure(3, wm), BackpressureState::Normal);
    assert_eq!(
        classify_backpressure_pure(4, wm),
        BackpressureState::Pressured
    );
    assert_eq!(
        classify_backpressure_pure(5, wm),
        BackpressureState::Pressured
    );
    assert_eq!(
        classify_backpressure_pure(6, wm),
        BackpressureState::Saturated
    );
    assert_eq!(
        classify_backpressure_pure(u32::MAX, wm),
        BackpressureState::Saturated
    );

    // Overflow checks reject u64::MAX wraparound without violating conservation.
    let near_max = QueueFlowAccounting {
        enqueued: u64::MAX,
        dequeued: u64::MAX,
        dropped: 0,
        depth: 0,
        capacity: 8,
    };
    assert!(near_max.is_conserved());
    assert_eq!(
        step_enqueue_pure(near_max, 1),
        Err(QueueFlowError::CounterOverflow)
    );
    assert_eq!(
        step_dequeue_one_pure(near_max),
        Err(QueueFlowError::QueueEmpty)
    );

    let bad_deq = QueueFlowAccounting {
        enqueued: u64::MAX,
        dequeued: u64::MAX,
        dropped: 0,
        depth: 1,
        capacity: 8,
    };
    assert_eq!(
        step_dequeue_one_pure(bad_deq),
        Err(QueueFlowError::CounterOverflow)
    );

    // Epoch ring bounds stay strictly inside 0..eff across extremes.
    assert_eq!(clamp_epoch_slot_count_pure(0), 1);
    assert_eq!(
        clamp_epoch_slot_count_pure(usize::MAX),
        MAX_EPOCH_SLOT_COUNT
    );
    assert_eq!(epoch_slot_index_pure(u64::MAX, 0), 0);
    assert_eq!(next_epoch_slot_index_pure(usize::MAX, 1), 0);
    assert_eq!(
        next_epoch_slot_index_pure(FENCE_LRU_SLOT_COUNT - 1, FENCE_LRU_SLOT_COUNT),
        0
    );
}

#[test]
fn deterministic_interleavings_preserve_gpu_net_asset_and_ui_invariants() {
    // 1. GPU frame ring: interleaved permit drop, commit, full-ring rejection, pop, and close.
    let gpu = GpuFrameRing::new(2, 2).expect("valid gpu ring");
    let p_drop = gpu.try_acquire_permit(128).expect("p_drop");
    let p_keep = gpu.try_acquire_permit(256).expect("p_keep");
    assert_eq!(
        gpu.try_acquire_permit(64).unwrap_err(),
        GpuHandoffError::NoStagingPermits
    );
    drop(p_drop);
    let p_two = gpu.try_acquire_permit(512).expect("p_two");
    p_keep
        .commit(GpuFrameSlot::new(1, 10, 256))
        .expect("commit 1");
    p_two
        .commit(GpuFrameSlot::new(2, 20, 512))
        .expect("commit 2");
    assert_eq!(
        gpu.try_push(GpuFrameSlot::new(3, 30, 64)).unwrap_err(),
        GpuHandoffError::RingFull
    );
    let f1 = gpu.try_pop().expect("pop 1");
    let f2 = gpu.try_pop().expect("pop 2");
    assert!(f1.is_intact() && f2.is_intact());
    assert_eq!((f1.frame_index, f2.frame_index), (1, 2));
    assert_eq!(gpu.completed_fence(), 20);
    gpu.close();
    assert_eq!(
        gpu.try_acquire_permit(64).unwrap_err(),
        GpuHandoffError::Closed
    );

    // 2. SeatCommandQueue: bounded full check, FIFO, disconnect drain, post-disconnect reject.
    let net = SeatCommandQueue::new(2, 2).expect("valid queue");
    net.try_enqueue(SeatCommand::new(2, 1, 10)).expect("enq 1");
    net.try_enqueue(SeatCommand::new(2, 2, 20)).expect("enq 2");
    assert_eq!(
        net.try_enqueue(SeatCommand::new(2, 3, 30)).unwrap_err(),
        NetHandoffError::QueueFull { capacity: 2 }
    );
    assert_eq!(net.try_dequeue().expect("deq 1").seq, 1);
    let drained = net.disconnect_and_drain();
    assert_eq!(drained.len(), 1);
    assert_eq!(drained[0].seq, 2);
    assert_eq!(
        net.try_enqueue(SeatCommand::new(2, 4, 40)).unwrap_err(),
        NetHandoffError::SeatDisconnected { seat_id: 2 }
    );

    // 3. AssetResidencySlot: stale-generation reads return None after recycle.
    let slot = AssetResidencySlot::new();
    let h1 = slot.begin_load(7).expect("gen 1 load");
    slot.publish(h1, 100).expect("gen 1 publish");
    let gen2 = slot.recycle(h1.generation).expect("recycle");
    assert_eq!(gen2, h1.generation + 1);
    assert!(slot.try_read(h1).is_none());
    let h2 = slot.begin_load(7).expect("gen 2 load");
    slot.publish(h2, 200).expect("gen 2 publish");
    assert_eq!(slot.try_read(h2).expect("gen 2 read").version_tag, 200);

    // 4. UiModeArbiter: conflicting concurrent transition is rejected, cancel rolls back cleanly.
    let arbiter = UiModeArbiter::new(UiMode::Title);
    let g1 = arbiter.begin_transition(UiMode::Lobby).expect("begin g1");
    assert_eq!(
        arbiter.begin_transition(UiMode::ActiveMatch).unwrap_err(),
        UiArbiterError::TransitionInProgress
    );
    let _ = arbiter.request_cancel_or_pause();
    assert_eq!(
        g1.commit().unwrap_err(),
        UiArbiterError::TransitionCancelled
    );
    assert_eq!(arbiter.metrics().mode, UiMode::Title);

    // 5. DualTlasSwap and FencePinnedLruCache deterministic interleavings.
    let tlas = DualTlasSwap::new(4);
    let lease_before = tlas.acquire_front_lease();
    let swapped = tlas.try_publish_and_swap(8).expect("swap 1");
    assert_eq!(lease_before.snapshot().generation, 1);
    assert_eq!(swapped.generation, 2);
    assert_eq!(swapped.instance_count, 8);
    // Swapping back while lease_before still pins buffer 0 fails closed with BackBufferInUse.
    assert!(tlas.try_publish_and_swap(16).is_err());
    drop(lease_before);
    let swapped2 = tlas.try_publish_and_swap(16).expect("swap 2");
    assert_eq!(swapped2.generation, 3);
    assert_eq!(swapped2.instance_count, 16);

    let lru = FencePinnedLruCache::new([10, 20], [1, 2]);
    assert!(lru.try_evict_lru().is_none());
    lru.advance_fence(10);
    let evicted = lru.try_evict_lru().expect("evict slot 0");
    assert_eq!(evicted.slot_index, 0);
    assert_eq!(evicted.evicted_at_fence, 10);
    assert!(lru.try_evict_lru().is_none());
    lru.advance_fence(20);
    let evicted2 = lru.try_evict_lru().expect("evict slot 1");
    assert_eq!(evicted2.slot_index, 1);
}

#[test]
fn showcase_audit_report_is_deterministic_and_zero_unsafe() {
    let r1 = run_loom_concurrency_showcase();
    let r2 = run_loom_concurrency_showcase();
    assert_eq!(r1, r2);
    assert_eq!(r1.digest, r2.digest);
    assert!(r1.all_invariants_passed);
    assert_eq!(r1.unsafe_blocks, 0);
    assert_eq!(LOOM_TOTAL_MODEL_COUNT, 15);
    assert_eq!(LOOM_TOTAL_ASYNC_FUTURE_COUNT, 10);

    let json = serde_json::to_string(&r1).expect("serialize audit report");
    assert!(json.is_ascii());
    let round: ef_loom_concurrency::LoomAuditReport =
        serde_json::from_str(&json).expect("deserialize audit report");
    assert_eq!(round, r1);
}
