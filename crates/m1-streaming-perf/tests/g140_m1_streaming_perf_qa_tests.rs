#![forbid(unsafe_code)]

use m1_streaming_perf::{
    CacheEvictionOutcome, DEFAULT_FRAME_STREAM_BYTES, DEFAULT_MAX_RETAINED_BLOCKS,
    DEFAULT_PREFETCH_QUEUE_CAP, LatencyDistributionUs, MAX_FRAME_STREAM_BYTES,
    MAX_PREFETCH_QUEUE_CAP, MIN_FRAME_STREAM_BYTES, MIN_PREFETCH_QUEUE_CAP,
    RECENT_DELTA_RING_CAPACITY, StreamSeq, StreamingBoundError, StreamingPerfError,
    StreamingPrototypeStore, SyntheticClinicalWorkload, SyntheticTokenStream, VirtualizedWindow,
    admit_frame_bytes_pure, clamp_frame_stream_bytes_pure, clamp_prefetch_queue_cap_pure,
    plan_cache_eviction_pure, validate_cache_eviction_pure, validate_frame_stream_bytes_pure,
    validate_prefetch_queue_cap_pure,
};

#[test]
fn streaming_budget_and_eviction_bounds_at_extremes() {
    assert_eq!(DEFAULT_PREFETCH_QUEUE_CAP, RECENT_DELTA_RING_CAPACITY);
    assert_eq!(MAX_PREFETCH_QUEUE_CAP, DEFAULT_MAX_RETAINED_BLOCKS);

    // Per-frame streaming byte budget exact min/max boundaries.
    assert_eq!(clamp_frame_stream_bytes_pure(0), MIN_FRAME_STREAM_BYTES);
    assert_eq!(
        clamp_frame_stream_bytes_pure(MIN_FRAME_STREAM_BYTES - 1),
        MIN_FRAME_STREAM_BYTES
    );
    assert_eq!(
        clamp_frame_stream_bytes_pure(MIN_FRAME_STREAM_BYTES),
        MIN_FRAME_STREAM_BYTES
    );
    assert_eq!(
        clamp_frame_stream_bytes_pure(DEFAULT_FRAME_STREAM_BYTES),
        DEFAULT_FRAME_STREAM_BYTES
    );
    assert_eq!(
        clamp_frame_stream_bytes_pure(MAX_FRAME_STREAM_BYTES),
        MAX_FRAME_STREAM_BYTES
    );
    assert_eq!(
        clamp_frame_stream_bytes_pure(u64::MAX),
        MAX_FRAME_STREAM_BYTES
    );

    assert_eq!(
        validate_frame_stream_bytes_pure(MIN_FRAME_STREAM_BYTES - 1),
        Err(StreamingBoundError::FrameBudgetOutOfRange {
            bytes: MIN_FRAME_STREAM_BYTES - 1,
        })
    );
    assert_eq!(
        validate_frame_stream_bytes_pure(MIN_FRAME_STREAM_BYTES),
        Ok(MIN_FRAME_STREAM_BYTES)
    );
    assert_eq!(
        validate_frame_stream_bytes_pure(MAX_FRAME_STREAM_BYTES),
        Ok(MAX_FRAME_STREAM_BYTES)
    );
    assert_eq!(
        validate_frame_stream_bytes_pure(MAX_FRAME_STREAM_BYTES + 1),
        Err(StreamingBoundError::FrameBudgetOutOfRange {
            bytes: MAX_FRAME_STREAM_BYTES + 1,
        })
    );

    // Prefetch queue capacity exact min/max boundaries.
    assert_eq!(clamp_prefetch_queue_cap_pure(0), MIN_PREFETCH_QUEUE_CAP);
    assert_eq!(
        clamp_prefetch_queue_cap_pure(usize::MAX),
        MAX_PREFETCH_QUEUE_CAP
    );
    assert_eq!(
        validate_prefetch_queue_cap_pure(MIN_PREFETCH_QUEUE_CAP - 1),
        Err(StreamingBoundError::PrefetchQueueCapOutOfRange { cap: 0 })
    );
    assert_eq!(
        validate_prefetch_queue_cap_pure(MIN_PREFETCH_QUEUE_CAP),
        Ok(MIN_PREFETCH_QUEUE_CAP)
    );
    assert_eq!(
        validate_prefetch_queue_cap_pure(MAX_PREFETCH_QUEUE_CAP),
        Ok(MAX_PREFETCH_QUEUE_CAP)
    );
    assert_eq!(
        validate_prefetch_queue_cap_pure(MAX_PREFETCH_QUEUE_CAP + 1),
        Err(StreamingBoundError::PrefetchQueueCapOutOfRange {
            cap: MAX_PREFETCH_QUEUE_CAP + 1,
        })
    );

    // Frame admission conservation under saturated queue and u64::MAX incoming.
    let (adm_over, def_over) = admit_frame_bytes_pure(
        MAX_FRAME_STREAM_BYTES + 50,
        u64::MAX,
        MAX_FRAME_STREAM_BYTES,
    );
    assert_eq!(adm_over, 0);
    assert_eq!(def_over, u64::MAX);

    let (adm_clamped, def_clamped) = admit_frame_bytes_pure(0, u64::MAX, 0);
    assert_eq!(adm_clamped, MIN_FRAME_STREAM_BYTES);
    assert_eq!(def_clamped, u64::MAX - MIN_FRAME_STREAM_BYTES);
    assert_eq!(adm_clamped.checked_add(def_clamped), Some(u64::MAX));

    // Cache eviction planning and verification at extremes.
    let zero_case = plan_cache_eviction_pure(0, 0);
    assert_eq!(zero_case.retained_bytes, 0);
    assert_eq!(zero_case.evicted_bytes, 0);
    assert!(validate_cache_eviction_pure(zero_case).is_ok());

    let exact_fit = plan_cache_eviction_pure(4_096, 4_096);
    assert_eq!(exact_fit.retained_bytes, 4_096);
    assert_eq!(exact_fit.evicted_bytes, 0);
    assert!(validate_cache_eviction_pure(exact_fit).is_ok());

    let evict_all = plan_cache_eviction_pure(u64::MAX, 0);
    assert_eq!(evict_all.retained_bytes, 0);
    assert_eq!(evict_all.evicted_bytes, u64::MAX);
    assert!(validate_cache_eviction_pure(evict_all).is_ok());

    let short_sum = CacheEvictionOutcome {
        prior_bytes: 500,
        max_cache_bytes: 300,
        retained_bytes: 200,
        evicted_bytes: 299,
    };
    assert_eq!(
        validate_cache_eviction_pure(short_sum),
        Err(StreamingBoundError::EvictionConservationViolation {
            prior_bytes: 500,
            retained_bytes: 200,
            evicted_bytes: 299,
        })
    );
}

#[test]
fn ring_buffers_retention_and_out_of_order_rejection() {
    let workload = SyntheticClinicalWorkload::generate();
    let window = VirtualizedWindow::new(0.0, 720.0, 28.0, 4).expect("valid window");
    let mut store = StreamingPrototypeStore::from_workload(workload, window);
    let mut stream = SyntheticTokenStream::starting_at(StreamSeq(1));

    // Applying a chunk before starting a stream fails closed.
    let early_chunk = stream.next_chunk(2);
    assert_eq!(
        store.apply_stream_chunk(early_chunk),
        Err(StreamingPerfError::NoActiveStreamingTurn)
    );

    // Retention floor clamps values below 64 up to 64 and evicts excess blocks.
    store.set_max_retained_blocks(1);
    assert!(store.blocks().len() <= 64);
    let evicted_after_clamp = store.blocks_evicted();
    assert!(evicted_after_clamp > 0);

    // Stream past RECENT_DELTA_RING_CAPACITY and verify FIFO ring bounds and zero reparses.
    let mut stream = SyntheticTokenStream::starting_at(StreamSeq(1));
    let _turn = store.begin_assistant_stream(StreamSeq(1));
    let extra_chunks = 40usize;
    let total_chunks = RECENT_DELTA_RING_CAPACITY + extra_chunks;
    for _ in 0..total_chunks {
        let chunk = stream.next_chunk(2);
        store.apply_stream_chunk(chunk).expect("in-order chunk");
    }

    assert_eq!(store.recent_deltas().len(), RECENT_DELTA_RING_CAPACITY);
    let oldest_seq = store.recent_deltas().front().expect("oldest delta").seq;
    let newest_seq = store.recent_deltas().back().expect("newest delta").seq;
    assert_eq!(oldest_seq.0, (extra_chunks as u64) + 1);
    assert_eq!(newest_seq.0, total_chunks as u64);
    assert!(store.blocks().len() <= 64);
    assert_eq!(store.full_reparse_count(), 0);
    assert_eq!(store.incremental_delta_count(), total_chunks as u64);

    // Out-of-order sequence number fails closed without mutating the ring.
    let mut wrong_stream = SyntheticTokenStream::starting_at(StreamSeq(newest_seq.0 + 5));
    let wrong_chunk = wrong_stream.next_chunk(2);
    assert_eq!(
        store.apply_stream_chunk(wrong_chunk),
        Err(StreamingPerfError::OutOfOrderStreamChunk {
            expected: newest_seq.next(),
            actual: StreamSeq(newest_seq.0 + 5),
        })
    );
    assert_eq!(store.recent_deltas().len(), RECENT_DELTA_RING_CAPACITY);
    assert_eq!(
        store.recent_deltas().back().expect("newest unchanged").seq,
        newest_seq
    );

    // VirtualizedWindow rejects non-finite geometry and ignores non-finite scroll deltas.
    assert!(matches!(
        VirtualizedWindow::new(0.0, f32::NAN, 28.0, 2),
        Err(StreamingPerfError::InvalidViewportGeometry { .. })
    ));
    assert!(matches!(
        VirtualizedWindow::new(0.0, 720.0, 0.0, 2),
        Err(StreamingPerfError::InvalidViewportGeometry { .. })
    ));
    let mut win = VirtualizedWindow::new(f32::NEG_INFINITY, 280.0, 28.0, 2).expect("valid");
    assert_eq!(win.scroll_offset_px, 0.0);
    win.scroll_by(f32::NAN, 100);
    assert_eq!(win.scroll_offset_px, 0.0);
    win.scroll_by(f32::INFINITY, 100);
    assert_eq!(win.scroll_offset_px, 0.0);
    let range = win.visible_range(5_000);
    assert!(range.len() <= win.max_materialized_rows());
    assert!(win.visible_range(0).is_empty());
    assert!(matches!(
        win.set_viewport_height(f32::INFINITY, 100),
        Err(StreamingPerfError::InvalidViewportGeometry { .. })
    ));
}

#[test]
fn latency_distribution_stats_and_edge_cases() {
    let empty = LatencyDistributionUs::from_samples(Vec::new());
    assert_eq!(empty.sample_count, 0);
    assert_eq!(empty.p50_us, 0.0);
    assert_eq!(empty.p95_us, 0.0);
    assert_eq!(empty.p99_us, 0.0);
    assert_eq!(empty.max_us, 0.0);
    assert_eq!(empty.mean_us, 0.0);
    assert_eq!(empty.stalls_over_50ms, 0);

    let single = LatencyDistributionUs::from_samples(vec![12_345.0]);
    assert_eq!(single.sample_count, 1);
    assert_eq!(single.p50_us, 12_345.0);
    assert_eq!(single.p95_us, 12_345.0);
    assert_eq!(single.p99_us, 12_345.0);
    assert_eq!(single.max_us, 12_345.0);
    assert_eq!(single.mean_us, 12_345.0);
    assert_eq!(single.stalls_over_50ms, 0);

    // Unsorted samples with exactly two values strictly above 50,000 us.
    let samples = vec![
        60_000.0, 10_000.0, 50_000.0, 20_000.0, 40_000.0, 30_000.0, 55_000.0, 5_000.0, 15_000.0,
        25_000.0, 35_000.0,
    ];
    let dist = LatencyDistributionUs::from_samples(samples);
    assert_eq!(dist.sample_count, 11);
    assert_eq!(dist.p50_us, 30_000.0);
    assert_eq!(dist.p95_us, 60_000.0);
    assert_eq!(dist.p99_us, 60_000.0);
    assert_eq!(dist.max_us, 60_000.0);
    assert!((dist.mean_us - (345_000.0 / 11.0)).abs() < 1e-6);
    assert_eq!(dist.stalls_over_50ms, 2);

    // Non-finite samples (NaN, +Inf, -Inf) are filtered out cleanly without poisoning stats.
    let mixed = LatencyDistributionUs::from_samples(vec![
        100.0,
        f64::NAN,
        f64::INFINITY,
        200.0,
        f64::NEG_INFINITY,
    ]);
    assert_eq!(mixed.sample_count, 2);
    assert_eq!(mixed.p50_us, 200.0);
    assert_eq!(mixed.max_us, 200.0);
    assert_eq!(mixed.mean_us, 150.0);
    assert_eq!(mixed.stalls_over_50ms, 0);

    // Only non-finite samples produce the safe zeroed empty distribution.
    let all_non_finite =
        LatencyDistributionUs::from_samples(vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY]);
    assert_eq!(all_non_finite, empty);
}
