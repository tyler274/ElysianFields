#![forbid(unsafe_code)]
//! G144.92 QA suite for `m1-streaming-perf`.
//!
//! Covers streaming byte-budget clamping, prefetch queue caps, frame byte
//! admission conservation, and overflow-safe cache eviction accounting.

use m1_streaming_perf::{
    CacheEvictionOutcome, MAX_FRAME_STREAM_BYTES, MAX_PREFETCH_QUEUE_CAP, MIN_FRAME_STREAM_BYTES,
    MIN_PREFETCH_QUEUE_CAP, StreamingBoundError, admit_frame_bytes_pure,
    clamp_frame_stream_bytes_pure, clamp_prefetch_queue_cap_pure, plan_cache_eviction_pure,
    validate_cache_eviction_pure, validate_frame_stream_bytes_pure,
    validate_prefetch_queue_cap_pure,
};

#[test]
fn streaming_budgets_and_queue_caps_clamp_and_reject_extremes() {
    assert_eq!(clamp_frame_stream_bytes_pure(0), MIN_FRAME_STREAM_BYTES);
    assert_eq!(
        clamp_frame_stream_bytes_pure(u64::MAX),
        MAX_FRAME_STREAM_BYTES
    );
    assert_eq!(
        validate_frame_stream_bytes_pure(MIN_FRAME_STREAM_BYTES - 1),
        Err(StreamingBoundError::FrameBudgetOutOfRange {
            bytes: MIN_FRAME_STREAM_BYTES - 1
        })
    );
    assert_eq!(
        validate_frame_stream_bytes_pure(MAX_FRAME_STREAM_BYTES + 1),
        Err(StreamingBoundError::FrameBudgetOutOfRange {
            bytes: MAX_FRAME_STREAM_BYTES + 1
        })
    );

    assert_eq!(clamp_prefetch_queue_cap_pure(0), MIN_PREFETCH_QUEUE_CAP);
    assert_eq!(
        clamp_prefetch_queue_cap_pure(usize::MAX),
        MAX_PREFETCH_QUEUE_CAP
    );
    assert!(matches!(
        validate_prefetch_queue_cap_pure(0),
        Err(StreamingBoundError::PrefetchQueueCapOutOfRange { cap: 0 })
    ));
}

#[test]
fn admission_and_eviction_conserve_bytes_without_overflow() {
    let (admitted, deferred) = admit_frame_bytes_pure(u64::MAX, u64::MAX, MAX_FRAME_STREAM_BYTES);
    assert_eq!(admitted, 0);
    assert_eq!(deferred, u64::MAX);

    let outcome = plan_cache_eviction_pure(u64::MAX, 1_024);
    assert_eq!(outcome.retained_bytes, 1_024);
    assert_eq!(outcome.evicted_bytes, u64::MAX - 1_024);
    assert!(validate_cache_eviction_pure(outcome).is_ok());

    let tampered = CacheEvictionOutcome {
        prior_bytes: 500,
        max_cache_bytes: 400,
        retained_bytes: 300,
        evicted_bytes: 100,
    };
    assert!(matches!(
        validate_cache_eviction_pure(tampered),
        Err(StreamingBoundError::EvictionConservationViolation { .. })
    ));
}
