#![forbid(unsafe_code)]
//! G140 QA integration tests for `ef-gpu-arena-verifier`: allocation bounds,
//! transient leak detection, handle soundness, tier budgets, and digest determinism.

use ef_gpu_arena_verifier::{
    ArenaError, BoundedArena, GpuArenaAllocator, GpuArenaAuditReport, GpuArenaKind,
    SHOWCASE_SOAK_FRAMES, align_up_checked, arena_tier_limit_bytes,
    audit_hosiery_uniform_alignment, checked_reservoir_ring_bytes, high_water_ratio_bps,
    is_valid_alignment, platform_reservoir_ring_spec, range_end_checked, ranges_overlap,
    run_gpu_arena_verifier_showcase, run_multi_frame_soak, validate_arena_tier_budget,
};
use ef_render_pathtrace::TargetProfile;
use ef_render_viewport_plan::PlatformRenderTarget;

#[test]
fn bounded_and_dynamic_allocator_bounds_alignment_and_overflow_guards() {
    // Zero capacity is accepted as an empty arena (0 free spans, rejects allocs);
    // zero slot limit fails closed with InvalidCapacity.
    let mut empty =
        GpuArenaAllocator::new(GpuArenaKind::BlasScratch, 0, 4).expect("zero-capacity arena");
    assert!(empty.check_conservation().is_ok());
    assert!(matches!(
        empty.alloc(1, 1, false),
        Err(ArenaError::OutOfCapacity { available: 0, .. })
    ));
    assert!(matches!(
        GpuArenaAllocator::new(GpuArenaKind::BlasScratch, 256, 0),
        Err(ArenaError::InvalidCapacity { .. })
    ));
    let mut empty_bounded =
        BoundedArena::<4, 8>::new(GpuArenaKind::TlasInstances, 0).expect("zero-capacity bounded");
    assert!(empty_bounded.check_conservation().is_ok());
    assert!(matches!(
        empty_bounded.alloc(1, 1, false),
        Err(ArenaError::OutOfCapacity { available: 0, .. })
    ));

    // Alignment and interval helper edge/overflow cases.
    assert!(is_valid_alignment(1));
    assert!(is_valid_alignment(1 << 63));
    assert!(!is_valid_alignment(0));
    assert!(!is_valid_alignment(6));
    assert_eq!(align_up_checked(0, 256), Some(0));
    assert_eq!(align_up_checked(1, 256), Some(256));
    assert_eq!(align_up_checked(u64::MAX, 2), None);
    assert_eq!(align_up_checked(u64::MAX, 1), Some(u64::MAX));
    assert_eq!(range_end_checked(u64::MAX - 3, 4), None);
    assert_eq!(range_end_checked(u64::MAX - 4, 4), Some(u64::MAX));
    assert!(!ranges_overlap(0, 16, 16, 32));
    assert!(ranges_overlap(0, 17, 16, 32));
    assert!(!ranges_overlap(0, 0, 0, 16));

    // Reservoir ring multiplication overflow rejection.
    assert_eq!(
        checked_reservoir_ring_bytes(u32::MAX, u32::MAX, 32, 2),
        None
    );
    assert_eq!(checked_reservoir_ring_bytes(1, 1, u64::MAX, 2), None);
    assert_eq!(
        checked_reservoir_ring_bytes(640, 360, 16, 2),
        Some(7_372_800)
    );

    // High-water ratio clamps cleanly to 0..=10_000 bps and handles zero capacity.
    assert_eq!(high_water_ratio_bps(0, 0), 0);
    assert_eq!(high_water_ratio_bps(50, 100), 5_000);
    assert_eq!(high_water_ratio_bps(200, 100), 10_000);

    // BoundedArena enforces exact slot/byte caps and coalesces on free.
    let mut bounded =
        BoundedArena::<3, 5>::new(GpuArenaKind::HosieryUniformBuffer, 192).expect("bounded arena");
    let a = bounded.alloc(48, 16, false).expect("alloc a");
    let b = bounded.alloc(48, 16, false).expect("alloc b");
    let c = bounded.alloc(48, 16, false).expect("alloc c");
    assert_eq!(bounded.live_bytes(), 144);
    assert_eq!(bounded.free_bytes(), 48);
    assert_eq!(bounded.live_slot_count(), 3);
    assert!(bounded.check_conservation().is_ok());
    assert!(matches!(
        bounded.alloc(16, 16, false),
        Err(ArenaError::OutOfCapacity { .. })
    ));

    // Free in middle -> outer order to exercise coalescing branches.
    bounded.free(b).expect("free b");
    bounded.free(a).expect("free a");
    bounded.free(c).expect("free c");
    assert_eq!(bounded.live_bytes(), 0);
    assert_eq!(bounded.free_bytes(), 192);
    assert!(bounded.check_conservation().is_ok());

    // Entire capacity is contiguous and reclaimable.
    let full = bounded.alloc(192, 16, false).expect("alloc full");
    assert_eq!(full.byte_offset, 0);
    assert_eq!(bounded.high_water_ratio_bps(), 10_000);
    bounded.free(full).expect("free full");
    assert!(bounded.check_conservation().is_ok());
}

#[test]
fn leak_detection_persistent_survival_and_stale_handle_rejection() {
    let mut arena =
        GpuArenaAllocator::new(GpuArenaKind::RestirReservoirRing, 512, 4).expect("arena");

    // Persistent allocation survives cleanly across frames while transient must drain.
    let persistent = arena.alloc(64, 16, false).expect("persistent");
    arena.begin_frame().expect("frame 0 begin");
    let transient_0 = arena.alloc(128, 16, true).expect("transient 0");
    let transient_1 = arena.alloc(64, 16, true).expect("transient 1");

    // Releasing only one transient still fails end_frame with exact leaked count & bytes.
    arena.free(transient_0).expect("free transient 0");
    let leak_err = arena
        .end_frame()
        .expect_err("remaining transient must fail closed");
    assert_eq!(
        leak_err,
        ArenaError::TransientLeakDetected {
            arena: GpuArenaKind::RestirReservoirRing,
            live_transient_count: 1,
            leaked_bytes: 64,
        }
    );
    assert!(arena.in_frame());
    assert_eq!(arena.current_frame(), 0);

    // Freeing the second transient lets frame 0 close cleanly while persistent stays live.
    arena.free(transient_1).expect("free transient 1");
    arena.end_frame().expect("frame 0 close");
    assert!(!arena.in_frame());
    assert_eq!(arena.current_frame(), 1);
    assert!(arena.verify_handle_live(persistent).is_ok());
    assert_eq!(arena.live_bytes(), 64);

    // Frame 1 with zero new transients closes cleanly.
    arena.begin_frame().expect("frame 1 begin");
    arena.end_frame().expect("frame 1 close");
    assert_eq!(arena.current_frame(), 2);

    // Double-free on transient_1, recycled-slot stale UAF on transient_0, forged offset,
    // and wrong-arena handles fail closed.
    assert!(matches!(
        arena.free(transient_1),
        Err(ArenaError::DoubleFree { .. })
    ));
    let recycled = arena.alloc(64, 16, false).expect("recycled slot");
    assert_eq!(recycled.slot_index, transient_0.slot_index);
    assert!(matches!(
        arena.free(transient_0),
        Err(ArenaError::UseAfterFree { .. })
    ));
    let mut forged = recycled;
    forged.byte_offset = forged.byte_offset.wrapping_add(16);
    assert!(matches!(
        arena.free(forged),
        Err(ArenaError::UseAfterFree { .. })
    ));

    let other = GpuArenaAllocator::new(GpuArenaKind::TextureLruPool, 512, 4).expect("other arena");
    assert!(matches!(
        other.verify_handle_live(persistent),
        Err(ArenaError::WrongArena {
            expected: GpuArenaKind::TextureLruPool,
            actual: GpuArenaKind::RestirReservoirRing,
        })
    ));

    arena.free(recycled).expect("free recycled");
    arena.free(persistent).expect("free persistent");
    assert_eq!(arena.live_bytes(), 0);
    assert!(arena.check_conservation().is_ok());
}

#[test]
fn tier_budget_edges_soak_stability_and_showcase_digest_determinism() {
    // Exact limit passes and limit + 1 fails closed for every (TargetProfile, GpuArenaKind).
    for profile in [
        TargetProfile::Desktop60Hz,
        TargetProfile::Desktop120Hz,
        TargetProfile::Handheld60Hz,
        TargetProfile::MobileWebGpu30Hz,
    ] {
        for kind in GpuArenaKind::ALL {
            let limit = arena_tier_limit_bytes(profile, kind);
            assert!(limit > 0);
            assert!(validate_arena_tier_budget(profile, kind, limit).is_ok());
            assert!(matches!(
                validate_arena_tier_budget(profile, kind, limit + 1),
                Err(ArenaError::VramTierExceeded {
                    observed_bytes,
                    limit_bytes,
                    ..
                }) if observed_bytes == limit + 1 && limit_bytes == limit
            ));
        }
    }

    // Platform reservoir specs always fit within their profile caps.
    for target in [
        PlatformRenderTarget::DesktopHardwareRt,
        PlatformRenderTarget::MobileHybridRt,
        PlatformRenderTarget::BrowserWebGpuPbr,
    ] {
        let (w, h, entry_bytes, slots) = platform_reservoir_ring_spec(target);
        let bytes = checked_reservoir_ring_bytes(w, h, entry_bytes, slots).expect("ring bytes");
        assert!(
            validate_arena_tier_budget(
                target.to_pathtrace_profile(),
                GpuArenaKind::RestirReservoirRing,
                bytes
            )
            .is_ok()
        );
    }

    // Hosiery uniform alignment and zeroed trailing padding remain exact.
    let hosiery = audit_hosiery_uniform_alignment();
    assert!(hosiery.size_is_aligned);
    assert!(hosiery.arena_alloc_aligned);
    assert!(hosiery.all_padding_zeroed);

    // Multi-frame soak handles 1 frame and showcase frame count with zero leak and zero growth.
    for frames in [1, 16, SHOWCASE_SOAK_FRAMES] {
        let soak = run_multi_frame_soak(frames).expect("soak succeeds");
        assert_eq!(soak.frame_count, frames);
        assert_eq!(soak.total_allocs, soak.total_frees);
        assert_eq!(soak.high_water_growth_bytes, 0);
        assert_eq!(soak.end_live_bytes, 0);
        assert!(soak.conservation_verified);
        assert!(soak.zero_leak_verified);
        assert!(soak.zero_growth_verified);
    }

    // Showcase report is deterministic, non-zero digest, pure ASCII JSON, and round-trips exactly.
    let first = run_gpu_arena_verifier_showcase();
    let second = run_gpu_arena_verifier_showcase();
    assert_eq!(first, second);
    assert_eq!(first.report_digest, second.report_digest);
    assert_ne!(first.report_digest, 0);
    assert!(first.all_passed);

    let json = serde_json::to_string(&first).expect("serialize showcase");
    assert!(json.is_ascii());
    let decoded: GpuArenaAuditReport = serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(decoded, first);
}
