#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-gpu-arena-verifier` covering overflow-free
//! alignment, reservoir-ring sizing, double-free rejection, and transient leak checks.

use ef_gpu_arena_verifier::{
    ArenaError, BoundedArena, GpuArenaAllocator, GpuArenaKind, align_up_checked,
    checked_reservoir_ring_bytes, high_water_ratio_bps, ranges_overlap,
};

#[test]
fn arena_alignment_and_overlap_guards_reject_overflow_and_invalid_align() {
    assert_eq!(align_up_checked(0, 0), None);
    assert_eq!(align_up_checked(17, 12), None);
    assert_eq!(align_up_checked(u64::MAX - 3, 16), None);
    assert_eq!(align_up_checked(1, 256), Some(256));
    assert_eq!(
        checked_reservoir_ring_bytes(u32::MAX, 4, u64::MAX / 2, 2),
        None
    );
    assert!(ranges_overlap(u64::MAX - 1, 8, 0, 4));
    assert!(!ranges_overlap(16, 0, 16, 16));
    assert_eq!(high_water_ratio_bps(u64::MAX, u64::MAX), 10_000);
    assert_eq!(high_water_ratio_bps(100, 0), 0);
}

#[test]
fn heap_and_bounded_arenas_enforce_double_free_and_conservation() {
    let mut heap = GpuArenaAllocator::new(GpuArenaKind::StagingUploadRing, 256, 4).expect("heap");
    heap.begin_frame().expect("begin heap frame");
    let h = heap.alloc(33, 16, true).expect("alloc transient");
    assert_eq!(h.byte_offset % 16, 0);
    assert!(matches!(
        heap.end_frame(),
        Err(ArenaError::TransientLeakDetected {
            live_transient_count: 1,
            leaked_bytes: 33,
            ..
        })
    ));
    heap.free(h).expect("free transient");
    assert!(matches!(heap.free(h), Err(ArenaError::DoubleFree { .. })));
    heap.end_frame().expect("clean end heap frame");
    assert!(heap.check_conservation().is_ok());

    let mut bounded =
        BoundedArena::<2, 3>::new(GpuArenaKind::BlasScratch, 128).expect("bounded arena");
    let b0 = bounded.alloc(16, 16, false).expect("b0");
    let b1 = bounded.alloc(16, 16, false).expect("b1");
    assert!(matches!(
        bounded.alloc(16, 16, false),
        Err(ArenaError::OutOfCapacity { .. })
    ));
    bounded.free(b0).expect("free b0");
    assert!(matches!(
        bounded.free(b0),
        Err(ArenaError::DoubleFree { .. })
    ));
    bounded.free(b1).expect("free b1");
    assert_eq!(bounded.live_bytes(), 0);
    assert_eq!(bounded.free_bytes(), 128);
    assert!(bounded.check_conservation().is_ok());
}
