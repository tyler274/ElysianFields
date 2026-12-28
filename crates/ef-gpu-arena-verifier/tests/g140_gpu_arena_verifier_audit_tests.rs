#![forbid(unsafe_code)]
//! Regression tests for ef-gpu-arena-verifier audit fixes.

use ef_gpu_arena_verifier::arena::MAX_ARENA_SLOTS;
use ef_gpu_arena_verifier::{
    ArenaError, GpuArenaAllocator, GpuArenaKind, audit_hosiery_uniform_alignment,
    run_gpu_arena_verifier_showcase, run_multi_frame_soak,
};

#[test]
fn allocator_rejects_max_slots_above_oom_cap() {
    let err = GpuArenaAllocator::new(GpuArenaKind::BlasScratch, 1024, MAX_ARENA_SLOTS + 1);
    assert!(matches!(err, Err(ArenaError::InvalidCapacity { .. })));

    let huge = GpuArenaAllocator::new(GpuArenaKind::StagingUploadRing, 1024, u32::MAX as usize);
    assert!(matches!(huge, Err(ArenaError::InvalidCapacity { .. })));
}

#[test]
fn tampered_overflowing_free_span_does_not_falsely_coalesce() {
    let arena = GpuArenaAllocator::new(GpuArenaKind::TlasInstances, 256, 2).expect("arena");
    let mut val = serde_json::to_value(&arena).expect("serialize");
    val["free_spans"] = serde_json::json!([
        { "offset": u64::MAX - 4, "len": 10 },
        { "offset": u64::MAX, "len": 1 }
    ]);
    let tampered: GpuArenaAllocator = serde_json::from_value(val).expect("deserialize");
    assert!(matches!(
        tampered.check_conservation(),
        Err(ArenaError::ConservationBroken { .. })
    ));
}

#[test]
fn alignment_soak_and_showcase_pass_after_audit_fixes() {
    let align = audit_hosiery_uniform_alignment();
    assert!(align.size_is_aligned);
    assert!(align.arena_alloc_aligned);
    assert!(align.all_padding_zeroed);

    let soak = run_multi_frame_soak(4).expect("soak");
    assert_eq!(soak.total_allocs, 14);
    assert_eq!(soak.total_frees, 14);
    assert!(soak.zero_leak_verified);
    assert!(soak.zero_growth_verified);

    let report = run_gpu_arena_verifier_showcase();
    assert!(report.all_passed);
    assert_ne!(report.report_digest, 0);
}
