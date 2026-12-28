#![forbid(unsafe_code)]
//! End-to-end invariant tests for `ef-gpu-arena-verifier`:
//! `u64::MAX` byte-count rejection, overflow-free alignment and ring sizing,
//! transient leak detection, double-free / stale-generation UAF rejection,
//! cross-arena handle rejection, and VRAM tier enforcement.

use ef_gpu_arena_verifier::{
    ArenaError, GpuArenaAllocator, GpuArenaKind, align_up_checked, arena_tier_limit_bytes,
    checked_reservoir_ring_bytes, high_water_ratio_bps, range_end_checked, ranges_overlap,
    run_gpu_arena_verifier_showcase, run_multi_frame_soak, validate_arena_tier_budget,
};
use ef_render_pathtrace::TargetProfile;

#[test]
fn u64_max_byte_counts_and_overflow_helpers_fail_closed() {
    assert_eq!(align_up_checked(u64::MAX, 16), None);
    assert_eq!(align_up_checked(16, 0), None);
    assert_eq!(align_up_checked(16, 3), None);
    assert_eq!(range_end_checked(u64::MAX, 1), None);
    assert!(ranges_overlap(u64::MAX, 8, 0, 16));
    assert_eq!(
        checked_reservoir_ring_bytes(u32::MAX, u32::MAX, 48, 2),
        None
    );
    assert_eq!(checked_reservoir_ring_bytes(1920, 1080, u64::MAX, 2), None);
    assert_eq!(high_water_ratio_bps(u64::MAX, 0), 0);
    assert_eq!(high_water_ratio_bps(u64::MAX, u64::MAX), 10_000);

    let mut arena = GpuArenaAllocator::new(GpuArenaKind::TlasInstances, 512, 4).expect("arena");
    assert!(matches!(
        arena.alloc(u64::MAX, 16, false),
        Err(ArenaError::OutOfCapacity { .. })
    ));
    assert!(matches!(
        arena.alloc(64, 0, false),
        Err(ArenaError::UnalignedAllocation { align: 0, .. })
    ));
    assert!(matches!(
        arena.alloc(0, 16, false),
        Err(ArenaError::ZeroLengthAllocation { .. })
    ));
    assert_eq!(arena.live_bytes(), 0);
    assert_eq!(arena.free_bytes(), 512);
    assert!(arena.check_conservation().is_ok());

    for profile in [
        TargetProfile::Desktop60Hz,
        TargetProfile::Desktop120Hz,
        TargetProfile::Handheld60Hz,
        TargetProfile::MobileWebGpu30Hz,
    ] {
        for kind in GpuArenaKind::ALL {
            assert!(matches!(
                validate_arena_tier_budget(profile, kind, u64::MAX),
                Err(ArenaError::VramTierExceeded { .. })
            ));
            let limit = arena_tier_limit_bytes(profile, kind);
            assert!(validate_arena_tier_budget(profile, kind, limit).is_ok());
        }
    }
}

#[test]
fn leak_double_free_uaf_and_cross_arena_handles_are_rejected() {
    let mut ring =
        GpuArenaAllocator::new(GpuArenaKind::RestirReservoirRing, 1024, 4).expect("ring");
    let mut other = GpuArenaAllocator::new(GpuArenaKind::BlasScratch, 1024, 4).expect("other");

    ring.begin_frame().expect("begin");
    let transient = ring.alloc(128, 16, true).expect("transient alloc");
    assert!(matches!(
        other.free(transient),
        Err(ArenaError::WrongArena { .. })
    ));
    assert!(matches!(
        ring.end_frame(),
        Err(ArenaError::TransientLeakDetected {
            live_transient_count: 1,
            leaked_bytes: 128,
            ..
        })
    ));

    ring.free(transient).expect("free transient");
    assert!(matches!(
        ring.free(transient),
        Err(ArenaError::DoubleFree { .. })
    ));
    let recycled = ring.alloc(128, 16, true).expect("recycled alloc");
    assert!(matches!(
        ring.free(transient),
        Err(ArenaError::UseAfterFree { .. })
    ));
    ring.free(recycled).expect("free recycled");
    ring.end_frame().expect("clean end");
    assert_eq!(ring.live_bytes(), 0);
    assert!(ring.check_conservation().is_ok());
}

#[test]
fn multi_frame_soak_and_showcase_verify_zero_leak_zero_growth() {
    let soak = run_multi_frame_soak(120).expect("120-frame soak");
    assert!(soak.conservation_verified);
    assert!(soak.zero_leak_verified);
    assert!(soak.zero_growth_verified);
    assert_eq!(soak.end_live_bytes, 0);

    let report = run_gpu_arena_verifier_showcase();
    assert!(report.all_passed);
    assert_ne!(report.report_digest, 0);
}
