#![forbid(unsafe_code)]

//! Integration QA covering upload priority-queue ordering, frame budget
//! conservation, fence-pinned LRU eviction safety, streaming residency/mip
//! clamping, and deterministic showcase residency digests.

use ef_asset_streaming::{
    DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME, FrameUploadBudget,
    MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME, PageKey, StreamingBoundsError, StreamingError,
    StreamingResidencyBudgetGuard, UploadPriorityQueue, clamp_io_queue_cap_pure,
    clamp_mip_target_pure, clamp_streaming_budget_bytes_pure, run_asset_streaming_showcase,
    try_reserve_residency_pure,
};
use ef_render_viewport_plan::PlatformRenderTarget;

#[test]
fn priority_queue_ordering_and_frame_upload_budget_conserve() {
    assert_eq!(
        FrameUploadBudget::for_target(PlatformRenderTarget::DesktopHardwareRt).limit_bytes(),
        DESKTOP_MAX_UPLOAD_BYTES_PER_FRAME
    );
    assert_eq!(
        FrameUploadBudget::for_target(PlatformRenderTarget::BrowserWebGpuPbr).limit_bytes(),
        MOBILE_WEBGPU_MAX_UPLOAD_BYTES_PER_FRAME
    );

    let mut budget = FrameUploadBudget::new(1_024).expect("1024 byte budget");
    let mut queue = UploadPriorityQueue::new();

    // Enqueue out-of-priority order to verify urgency -> coverage -> frame -> FIFO.
    let low = PageKey::new(1, 2, 0, 0);
    let hi_cov = PageKey::new(1, 0, 1, 0);
    let hi_old = PageKey::new(1, 0, 0, 0);
    let oversize = PageKey::new(1, 1, 0, 0);

    let _ = queue.push(low, 512, 100, 1, 0).expect("low");
    let _ = queue.push(hi_cov, 512, 9_000, 10, 2).expect("hi_cov");
    let _ = queue.push(hi_old, 512, 9_000, 10, 1).expect("hi_old");
    let _ = queue.push(oversize, 2_048, 9_999, 20, 0).expect("oversize");

    let drain1 = queue.drain_within_budget(&mut budget);
    assert_eq!(drain1.oversized_rejected.len(), 1);
    assert_eq!(drain1.oversized_rejected[0].page, oversize);
    assert_eq!(drain1.scheduled.len(), 2);
    assert_eq!(drain1.scheduled[0].page, hi_old);
    assert_eq!(drain1.scheduled[1].page, hi_cov);
    assert_eq!(drain1.scheduled_bytes, 1_024);
    assert_eq!(drain1.deferred_count, 1);
    assert!(budget.check_conservation().is_ok());

    budget.advance_frame();
    let drain2 = queue.drain_within_budget(&mut budget);
    assert_eq!(drain2.scheduled.len(), 1);
    assert_eq!(drain2.scheduled[0].page, low);
    assert!(queue.is_empty());
    assert!(budget.check_conservation().is_ok());
}

#[test]
fn fence_pinned_lru_eviction_and_residency_mip_bounds_hold() {
    let mut pool = ef_asset_streaming::FencePinnedLruPool::new(2).expect("pool of 2");
    let p0 = PageKey::new(7, 0, 0, 0);
    let p1 = PageKey::new(7, 0, 1, 0);
    let s0 = pool.allocate_slot(p0, 1, 10).expect("alloc s0");
    let s1 = pool.allocate_slot(p1, 2, 20).expect("alloc s1");
    pool.touch_slot(s0, 5).expect("touch s0 newer than s1");

    // Cannot evict either slot while fence < 10.
    assert!(matches!(
        pool.evict_lru(9, 1),
        Err(StreamingError::PoolExhausted {
            pinned_slots: 2,
            ..
        })
    ));

    // At fence 15, only s0 (pinned until 10) is evictable even though s1 is older.
    let evicted = pool.evict_lru(15, 1).expect("evict s0 at fence 15");
    assert_eq!(evicted.len(), 1);
    assert_eq!(evicted[0].page, p0);
    assert!(evicted[0].generation_after > evicted[0].generation_before);
    assert!(pool.slot_for_page(p1) == Some(s1));
    assert!(pool.slot_for_page(p0).is_none());
    assert!(pool.verify_no_use_after_free().is_ok());

    // Pure residency/mip/queue bounds.
    let min_b = clamp_streaming_budget_bytes_pure(0);
    let max_b = clamp_streaming_budget_bytes_pure(u64::MAX);
    assert!(min_b < max_b);
    assert_eq!(clamp_io_queue_cap_pure(0), 1);
    assert_eq!(clamp_io_queue_cap_pure(u32::MAX), 256);
    assert_eq!(clamp_mip_target_pure(99, 1, 4), 4);
    assert_eq!(clamp_mip_target_pure(0, 1, 4), 1);
    assert_eq!(
        try_reserve_residency_pure(800, 1_000, 300),
        (800, 100, false)
    );

    let mut guard = StreamingResidencyBudgetGuard::new(min_b, 2, 1, 5).expect("valid guard");
    assert_eq!(guard.set_target_mip(0), 1);
    assert_eq!(guard.set_target_mip(99), 5);
    assert!(guard.try_allocate_bytes(min_b).is_ok());
    assert_eq!(
        guard.try_allocate_bytes(1),
        Err(StreamingBoundsError::ResidencyOverflow {
            resident_bytes: min_b,
            requested_bytes: 1,
            budget_bytes: min_b,
        })
    );
    assert_eq!(
        guard.evict_bytes(min_b + 1),
        Err(StreamingBoundsError::EvictionUnderflow {
            resident_bytes: min_b,
            evict_bytes: min_b + 1,
        })
    );
    assert!(guard.evict_bytes(min_b / 2).is_ok());
    assert!(guard.enqueue_io().is_ok());
    assert!(guard.enqueue_io().is_ok());
    assert!(matches!(
        guard.enqueue_io(),
        Err(StreamingBoundsError::IoQueueFull { .. })
    ));
    assert!(guard.complete_io().is_ok());
    assert!(guard.is_budget_conserved());
}

#[test]
fn residency_guard_and_showcase_digests_are_deterministic() {
    let mut g1 = StreamingResidencyBudgetGuard::new(2 * 1024 * 1024, 4, 0, 4).expect("g1");
    let mut g2 = StreamingResidencyBudgetGuard::new(2 * 1024 * 1024, 4, 0, 4).expect("g2");
    let _ = g1.try_allocate_bytes(4096).expect("alloc 1");
    let _ = g2.try_allocate_bytes(4096).expect("alloc 2");
    let _ = g1.set_target_mip(2);
    let _ = g2.set_target_mip(2);
    assert_eq!(g1.digest_u64(), g2.digest_u64());
    assert_ne!(g1.digest_u64(), 0);

    let r1 = run_asset_streaming_showcase();
    let r2 = run_asset_streaming_showcase();
    assert_eq!(r1, r2);
    assert_eq!(r1.report_digest, r2.report_digest);
    assert!(r1.aniso_16x_border_valid);
    assert!(r1.eviction_safety_verified);
}
