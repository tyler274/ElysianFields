#![forbid(unsafe_code)]
//! G146.39 end-to-end QA suite for `m1-streaming-perf`:
//! - Streaming byte budgets, queue caps, admission conservation, and overflow-safe cache eviction

use m1_streaming_perf::{
    MAX_FRAME_STREAM_BYTES, MAX_PREFETCH_QUEUE_CAP, StreamingBoundError, admit_frame_bytes_pure,
    clamp_frame_stream_bytes_pure, clamp_prefetch_queue_cap_pure, plan_cache_eviction_pure,
    validate_cache_eviction_pure, validate_frame_stream_bytes_pure,
};

#[test]
fn streaming_perf_budgets_admission_and_eviction_conserve_safe() {
    assert_eq!(
        clamp_frame_stream_bytes_pure(u64::MAX),
        MAX_FRAME_STREAM_BYTES
    );
    assert_eq!(
        clamp_prefetch_queue_cap_pure(usize::MAX),
        MAX_PREFETCH_QUEUE_CAP
    );
    assert!(matches!(
        validate_frame_stream_bytes_pure(MAX_FRAME_STREAM_BYTES + 1),
        Err(StreamingBoundError::FrameBudgetOutOfRange { .. })
    ));

    let (admitted, deferred) = admit_frame_bytes_pure(u64::MAX, u64::MAX, MAX_FRAME_STREAM_BYTES);
    assert_eq!((admitted, deferred), (0, u64::MAX));

    let evicted = plan_cache_eviction_pure(u64::MAX, 2_048);
    assert_eq!(evicted.retained_bytes, 2_048);
    assert!(validate_cache_eviction_pure(evicted).is_ok());
}
