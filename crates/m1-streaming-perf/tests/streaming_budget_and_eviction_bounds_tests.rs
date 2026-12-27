#![forbid(unsafe_code)]

use m1_streaming_perf::streaming_budget_and_eviction_bounds::{
    CacheEvictionOutcome, DEFAULT_FRAME_STREAM_BYTES, DEFAULT_PREFETCH_QUEUE_CAP,
    MAX_FRAME_STREAM_BYTES, MAX_PREFETCH_QUEUE_CAP, MIN_FRAME_STREAM_BYTES, MIN_PREFETCH_QUEUE_CAP,
    STREAMING_BOUNDS_KANI_HARNESS_COUNT, StreamingBoundError, admit_frame_bytes_pure,
    clamp_frame_stream_bytes_pure, clamp_prefetch_queue_cap_pure, plan_cache_eviction_pure,
    validate_cache_eviction_pure, validate_frame_stream_bytes_pure,
    validate_prefetch_queue_cap_pure,
};
use m1_streaming_perf::{DEFAULT_MAX_RETAINED_BLOCKS, RECENT_DELTA_RING_CAPACITY};

#[test]
fn frame_stream_budget_and_prefetch_queue_contract() {
    assert_eq!(DEFAULT_PREFETCH_QUEUE_CAP, RECENT_DELTA_RING_CAPACITY);
    assert_eq!(MAX_PREFETCH_QUEUE_CAP, DEFAULT_MAX_RETAINED_BLOCKS);
    assert_eq!(STREAMING_BOUNDS_KANI_HARNESS_COUNT, 2);

    assert_eq!(clamp_frame_stream_bytes_pure(0), MIN_FRAME_STREAM_BYTES);
    assert_eq!(
        clamp_frame_stream_bytes_pure(MAX_FRAME_STREAM_BYTES + 10_000),
        MAX_FRAME_STREAM_BYTES
    );
    assert_eq!(
        validate_frame_stream_bytes_pure(DEFAULT_FRAME_STREAM_BYTES),
        Ok(DEFAULT_FRAME_STREAM_BYTES)
    );
    assert_eq!(
        validate_frame_stream_bytes_pure(0),
        Err(StreamingBoundError::FrameBudgetOutOfRange { bytes: 0 })
    );

    assert_eq!(clamp_prefetch_queue_cap_pure(0), MIN_PREFETCH_QUEUE_CAP);
    assert_eq!(
        clamp_prefetch_queue_cap_pure(MAX_PREFETCH_QUEUE_CAP + 50),
        MAX_PREFETCH_QUEUE_CAP
    );
    assert_eq!(
        validate_prefetch_queue_cap_pure(0),
        Err(StreamingBoundError::PrefetchQueueCapOutOfRange { cap: 0 })
    );
    assert_eq!(
        validate_prefetch_queue_cap_pure(DEFAULT_PREFETCH_QUEUE_CAP),
        Ok(DEFAULT_PREFETCH_QUEUE_CAP)
    );

    assert_eq!(
        admit_frame_bytes_pure(100_000, 200_000, DEFAULT_FRAME_STREAM_BYTES),
        (162_144, 37_856)
    );
    assert_eq!(
        admit_frame_bytes_pure(MAX_FRAME_STREAM_BYTES, 4_096, MAX_FRAME_STREAM_BYTES),
        (0, 4_096)
    );
}

#[test]
fn cache_eviction_conservation_contract() {
    let under = plan_cache_eviction_pure(512, 1_024);
    assert_eq!(under.retained_bytes, 512);
    assert_eq!(under.evicted_bytes, 0);
    assert!(validate_cache_eviction_pure(under).is_ok());

    let over = plan_cache_eviction_pure(u64::MAX, 4_096);
    assert_eq!(over.retained_bytes, 4_096);
    assert_eq!(over.evicted_bytes, u64::MAX - 4_096);
    assert!(validate_cache_eviction_pure(over).is_ok());

    let overflow_bad = CacheEvictionOutcome {
        prior_bytes: 100,
        max_cache_bytes: 100,
        retained_bytes: 100,
        evicted_bytes: u64::MAX,
    };
    assert_eq!(
        validate_cache_eviction_pure(overflow_bad),
        Err(StreamingBoundError::EvictionConservationViolation {
            prior_bytes: 100,
            retained_bytes: 100,
            evicted_bytes: u64::MAX,
        })
    );

    let budget_bad = CacheEvictionOutcome {
        prior_bytes: 200,
        max_cache_bytes: 100,
        retained_bytes: 150,
        evicted_bytes: 50,
    };
    assert_eq!(
        validate_cache_eviction_pure(budget_bad),
        Err(StreamingBoundError::CacheBudgetExceeded {
            retained_bytes: 150,
            max_cache_bytes: 100,
        })
    );
}
