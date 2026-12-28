//! G143 QA tests for `ef-gpu-arena-verifier` lifetime hazard rejection,
//! transient leak detection, and cross-platform tier/uniform alignment audits.

#![forbid(unsafe_code)]

use ef_gpu_arena_verifier::{
    ArenaError, GpuArenaAllocator, GpuArenaKind, arena_tier_limit_bytes,
    audit_hosiery_uniform_alignment, run_gpu_arena_verifier_showcase, validate_arena_tier_budget,
};
use ef_render_pathtrace::TargetProfile;

#[test]
fn arena_allocator_rejects_double_free_use_after_free_wrong_arena_and_leaks() {
    let mut a = GpuArenaAllocator::new(GpuArenaKind::StagingUploadRing, 4096, 8).expect("arena");
    let mut b = GpuArenaAllocator::new(GpuArenaKind::TlasInstances, 4096, 8).expect("arena");

    assert!(matches!(
        a.alloc(0, 256, false),
        Err(ArenaError::ZeroLengthAllocation { .. })
    ));
    assert!(matches!(
        a.alloc(64, 3, false),
        Err(ArenaError::UnalignedAllocation { .. })
    ));

    let h = a.alloc(256, 256, false).expect("alloc ok");
    assert!(matches!(b.free(h), Err(ArenaError::WrongArena { .. })));

    a.free(h).expect("first free ok");
    assert!(matches!(a.free(h), Err(ArenaError::DoubleFree { .. })));
    assert!(matches!(
        a.verify_handle_live(h),
        Err(ArenaError::DoubleFree { .. })
    ));

    // Reallocating the slot advances its generation so the old handle triggers UseAfterFree.
    let h2 = a.alloc(256, 256, false).expect("realloc ok");
    assert!(matches!(
        a.verify_handle_live(h),
        Err(ArenaError::UseAfterFree { .. })
    ));
    a.free(h2).expect("free h2 ok");

    // Unreleased transient allocation must fail frame boundary check.
    a.begin_frame().expect("begin frame");
    let t = a.alloc(256, 256, true).expect("transient alloc");
    assert!(matches!(
        a.end_frame(),
        Err(ArenaError::TransientLeakDetected { .. })
    ));
    a.free(t).expect("cleanup ok");
    a.end_frame().expect("clean end frame");
    assert_eq!(a.live_bytes(), 0);
    assert!(a.check_conservation().is_ok());
}

#[test]
fn hosiery_uniform_alignment_and_tier_limits_validate_cleanly() {
    let hosiery = audit_hosiery_uniform_alignment();
    assert!(hosiery.size_is_aligned);
    assert!(hosiery.arena_alloc_aligned);
    assert!(hosiery.all_padding_zeroed);
    assert!(hosiery.verified_weave_count > 0);

    for profile in [
        TargetProfile::Desktop60Hz,
        TargetProfile::Desktop120Hz,
        TargetProfile::Handheld60Hz,
        TargetProfile::MobileWebGpu30Hz,
    ] {
        for kind in GpuArenaKind::ALL {
            let cap = arena_tier_limit_bytes(profile, kind);
            assert!(cap > 0);
            assert!(validate_arena_tier_budget(profile, kind, cap).is_ok());
            assert!(matches!(
                validate_arena_tier_budget(profile, kind, cap.saturating_add(1)),
                Err(ArenaError::VramTierExceeded { .. })
            ));
        }
    }
}

#[test]
fn showcase_audit_is_deterministic_zero_leak_and_zero_growth() {
    let r1 = run_gpu_arena_verifier_showcase();
    let r2 = run_gpu_arena_verifier_showcase();
    assert_eq!(r1.report_digest, r2.report_digest);
    assert!(r1.all_passed);
    assert!(r1.soak.zero_leak_verified);
    assert!(r1.soak.zero_growth_verified);
    assert!(r1.soak.conservation_verified);
    assert_eq!(r1.soak.end_live_bytes, 0);
}
