#![forbid(unsafe_code)]
//! Fixed-budget GPU resource lifetime verifier, slab/ring arenas,
//! multi-platform VRAM tier budget audits, and bounded formal verification harnesses.

pub mod arena;
pub mod audit;
#[cfg(kani)]
mod proofs;

pub use arena::{
    ArenaError, BoundedArena, GpuArenaAllocator, GpuArenaKind, GpuResourceHandle, align_up_checked,
    checked_reservoir_ring_bytes, high_water_ratio_bps, is_valid_alignment, range_end_checked,
    ranges_overlap,
};
pub use audit::{
    ArenaTierCap, BYTES_PER_MIB, GpuArenaAuditReport, HOSIERY_UNIFORM_ALIGNMENT_BYTES,
    HosieryUniformAlignmentAudit, PlatformArenaAudit, SHOWCASE_SOAK_FRAMES, SoakAuditResult,
    arena_tier_limit_bytes, audit_hosiery_uniform_alignment, platform_reservoir_ring_spec,
    profile_label, run_gpu_arena_verifier_showcase, run_multi_frame_soak,
    validate_arena_tier_budget,
};

#[cfg(test)]
mod tests {
    use ef_render_pathtrace::TargetProfile;
    use ef_render_viewport_plan::PlatformRenderTarget;

    use super::*;

    #[test]
    fn allocator_rejects_zero_length_and_invalid_alignment() {
        let mut arena = GpuArenaAllocator::new(GpuArenaKind::StagingUploadRing, 1024, 4)
            .expect("arena creation");

        assert!(matches!(
            arena.alloc(0, 16, false),
            Err(ArenaError::ZeroLengthAllocation { .. })
        ));
        assert!(matches!(
            arena.alloc(64, 0, false),
            Err(ArenaError::UnalignedAllocation { align: 0, .. })
        ));
        assert!(matches!(
            arena.alloc(64, 12, false),
            Err(ArenaError::UnalignedAllocation { align: 12, .. })
        ));
        assert_eq!(arena.live_bytes(), 0);
        assert_eq!(arena.free_bytes(), 1024);
        assert!(arena.check_conservation().is_ok());
    }

    #[test]
    fn allocator_preserves_alignment_gaps_and_coalesces_on_free() {
        let mut arena =
            GpuArenaAllocator::new(GpuArenaKind::HosieryUniformBuffer, 512, 8).expect("arena");

        let a = arena.alloc(10, 1, false).expect("alloc a");
        let b = arena.alloc(48, 16, false).expect("alloc b");
        let c = arena.alloc(5, 1, false).expect("alloc c");
        let d = arena.alloc(64, 64, false).expect("alloc d");

        assert_eq!(b.byte_offset % 16, 0);
        assert_eq!(d.byte_offset % 64, 0);
        assert_eq!(arena.live_bytes(), 10 + 48 + 5 + 64);
        assert_eq!(arena.live_bytes() + arena.free_bytes(), 512);
        assert!(arena.check_conservation().is_ok());

        // Free out of order so both prefix and suffix coalescing branches execute.
        arena.free(b).expect("free b");
        assert!(arena.check_conservation().is_ok());
        arena.free(d).expect("free d");
        assert!(arena.check_conservation().is_ok());
        arena.free(a).expect("free a");
        assert!(arena.check_conservation().is_ok());
        arena.free(c).expect("free c");
        assert!(arena.check_conservation().is_ok());

        assert_eq!(arena.live_bytes(), 0);
        assert_eq!(arena.free_bytes(), 512);
        // Full 512-byte contiguous block must be reclaimable after coalescing.
        let whole = arena.alloc(512, 16, false).expect("reclaim full capacity");
        assert_eq!(whole.byte_offset, 0);
        arena.free(whole).expect("free whole");
        assert!(arena.check_conservation().is_ok());
    }

    #[test]
    fn allocator_rejects_double_free_and_stale_generation_uaf() {
        let mut arena = GpuArenaAllocator::new(GpuArenaKind::BlasScratch, 256, 2).expect("arena");

        let h1 = arena.alloc(64, 16, false).expect("alloc h1");
        assert!(arena.verify_handle_live(h1).is_ok());
        arena.free(h1).expect("free h1");

        assert!(matches!(
            arena.free(h1),
            Err(ArenaError::DoubleFree {
                arena: GpuArenaKind::BlasScratch,
                slot_index: 0,
                generation: 1,
            })
        ));
        assert!(arena.verify_handle_live(h1).is_err());

        let h2 = arena.alloc(64, 16, false).expect("alloc h2");
        assert_eq!(h2.slot_index, h1.slot_index);
        assert_eq!(h2.generation, 2);

        assert!(matches!(
            arena.free(h1),
            Err(ArenaError::UseAfterFree {
                arena: GpuArenaKind::BlasScratch,
                slot_index: 0,
                handle_generation: 1,
                current_generation: 2,
            })
        ));

        // Mismatched length/offset on active generation must also fail closed.
        let mut tampered = h2;
        tampered.byte_len = 32;
        assert!(matches!(
            arena.free(tampered),
            Err(ArenaError::UseAfterFree { .. })
        ));

        // Out-of-bounds slot index fails closed.
        let mut oob = h2;
        oob.slot_index = 99;
        assert!(matches!(
            arena.free(oob),
            Err(ArenaError::UseAfterFree { .. })
        ));

        assert_eq!(arena.live_bytes(), 64);
        arena.free(h2).expect("free h2");
        assert_eq!(arena.live_bytes(), 0);
    }

    #[test]
    fn allocator_rejects_wrong_arena_handles() {
        let mut a = GpuArenaAllocator::new(GpuArenaKind::BlasScratch, 256, 4).expect("arena a");
        let mut b = GpuArenaAllocator::new(GpuArenaKind::TlasInstances, 256, 4).expect("arena b");

        let handle = a.alloc(32, 16, false).expect("alloc from a");
        assert!(matches!(
            b.free(handle),
            Err(ArenaError::WrongArena {
                expected: GpuArenaKind::TlasInstances,
                actual: GpuArenaKind::BlasScratch,
            })
        ));
        assert!(matches!(
            b.verify_handle_live(handle),
            Err(ArenaError::WrongArena { .. })
        ));
        assert_eq!(a.live_bytes(), 32);
        assert_eq!(b.live_bytes(), 0);
    }

    #[test]
    fn allocator_fails_closed_on_transient_leak_and_bad_frame_transitions() {
        let mut arena =
            GpuArenaAllocator::new(GpuArenaKind::RestirReservoirRing, 1024, 4).expect("arena");

        assert!(matches!(
            arena.end_frame(),
            Err(ArenaError::FrameStateViolation { .. })
        ));

        arena.begin_frame().expect("begin frame");
        assert!(matches!(
            arena.begin_frame(),
            Err(ArenaError::FrameStateViolation { .. })
        ));

        let persistent = arena.alloc(64, 16, false).expect("persistent alloc");
        let transient = arena.alloc(128, 16, true).expect("transient alloc");

        let err = arena
            .end_frame()
            .expect_err("live transient must fail end_frame");
        assert_eq!(
            err,
            ArenaError::TransientLeakDetected {
                arena: GpuArenaKind::RestirReservoirRing,
                live_transient_count: 1,
                leaked_bytes: 128,
            }
        );
        assert!(arena.in_frame());
        assert_eq!(arena.current_frame(), 0);

        arena.free(transient).expect("free transient");
        arena.end_frame().expect("clean end frame");
        assert!(!arena.in_frame());
        assert_eq!(arena.current_frame(), 1);
        assert_eq!(arena.live_bytes(), 64);

        arena.free(persistent).expect("free persistent");
        assert_eq!(arena.live_bytes(), 0);
    }

    #[test]
    fn allocator_enforces_byte_and_slot_capacity_limits() {
        let mut arena =
            GpuArenaAllocator::new(GpuArenaKind::TextureLruPool, 128, 2).expect("arena");

        let a = arena.alloc(32, 16, false).expect("slot 0");
        let b = arena.alloc(32, 16, false).expect("slot 1");
        assert_eq!(arena.live_slot_count(), 2);

        // Slot capacity exhausted even though 64 bytes remain free.
        assert!(matches!(
            arena.alloc(16, 16, false),
            Err(ArenaError::OutOfCapacity {
                available: 64,
                requested: 16,
                ..
            })
        ));

        arena.free(b).expect("free b");
        // Byte capacity exhausted when requesting larger than 96 free bytes.
        assert!(matches!(
            arena.alloc(100, 16, false),
            Err(ArenaError::OutOfCapacity {
                available: 96,
                requested: 100,
                ..
            })
        ));
        assert_eq!(arena.peak_live_bytes(), 64);
        assert_eq!(arena.high_water_ratio_bps(), 5000);
        arena.free(a).expect("free a");
    }

    #[test]
    fn allocator_rejects_zero_max_slots() {
        assert!(matches!(
            GpuArenaAllocator::new(GpuArenaKind::BlasScratch, 1024, 0),
            Err(ArenaError::InvalidCapacity { .. })
        ));
    }

    #[test]
    fn alignment_and_overlap_helpers_handle_boundaries_and_overflow() {
        assert!(is_valid_alignment(1));
        assert!(is_valid_alignment(16));
        assert!(is_valid_alignment(1 << 63));
        assert!(!is_valid_alignment(0));
        assert!(!is_valid_alignment(15));

        assert_eq!(align_up_checked(0, 16), Some(0));
        assert_eq!(align_up_checked(1, 16), Some(16));
        assert_eq!(align_up_checked(16, 16), Some(16));
        assert_eq!(align_up_checked(u64::MAX, 2), None);
        assert_eq!(align_up_checked(10, 3), None);

        assert_eq!(range_end_checked(u64::MAX, 1), None);
        assert!(ranges_overlap(0, 16, 8, 16));
        assert!(!ranges_overlap(0, 16, 16, 16));
        assert!(!ranges_overlap(10, 0, 10, 16));
        assert!(ranges_overlap(u64::MAX, 4, 0, 16));
    }

    #[test]
    fn reservoir_ring_bytes_formula_detects_overflow() {
        assert_eq!(
            checked_reservoir_ring_bytes(960, 540, 32, 2),
            Some(33_177_600)
        );
        assert_eq!(
            checked_reservoir_ring_bytes(640, 360, 16, 2),
            Some(7_372_800)
        );
        assert_eq!(checked_reservoir_ring_bytes(0, 1080, 64, 2), Some(0));
        assert_eq!(
            checked_reservoir_ring_bytes(u32::MAX, u32::MAX, 64, 2),
            None
        );
    }

    #[test]
    fn high_water_ratio_bps_clamps_safely() {
        assert_eq!(high_water_ratio_bps(0, 0), 0);
        assert_eq!(high_water_ratio_bps(0, 1000), 0);
        assert_eq!(high_water_ratio_bps(250, 1000), 2500);
        assert_eq!(high_water_ratio_bps(1000, 1000), 10_000);
        assert_eq!(high_water_ratio_bps(2000, 1000), 10_000);
    }

    #[test]
    fn bounded_arena_matches_allocator_invariants() {
        let mut arena =
            BoundedArena::<3, 4>::new(GpuArenaKind::RestirReservoirRing, 256).expect("bounded");
        assert!(matches!(
            BoundedArena::<2, 2>::new(GpuArenaKind::BlasScratch, 128),
            Err(ArenaError::InvalidCapacity { .. })
        ));

        arena.begin_frame().expect("begin");
        let a = arena.alloc(17, 1, false).expect("a");
        let b = arena.alloc(48, 16, true).expect("b");
        let c = arena.alloc(32, 32, true).expect("c");
        assert_eq!(b.byte_offset % 16, 0);
        assert_eq!(c.byte_offset % 32, 0);
        assert!(arena.check_conservation().is_ok());
        assert!(matches!(
            arena.end_frame(),
            Err(ArenaError::TransientLeakDetected {
                live_transient_count: 2,
                leaked_bytes: 80,
                ..
            })
        ));

        arena.free(b).expect("free b");
        assert!(matches!(arena.free(b), Err(ArenaError::DoubleFree { .. })));
        arena.free(c).expect("free c");
        arena.end_frame().expect("clean end");
        arena.free(a).expect("free a");
        assert_eq!(arena.live_bytes(), 0);
        assert_eq!(arena.free_bytes(), 256);
        assert!(arena.check_conservation().is_ok());
    }

    #[test]
    fn vram_tier_budget_validator_enforces_desktop_mobile_and_webgpu_caps() {
        for profile in [
            TargetProfile::Desktop60Hz,
            TargetProfile::Handheld60Hz,
            TargetProfile::MobileWebGpu30Hz,
        ] {
            let mut sum = 0_u64;
            for kind in GpuArenaKind::ALL {
                let limit = arena_tier_limit_bytes(profile, kind);
                assert!(limit > 0);
                assert!(validate_arena_tier_budget(profile, kind, limit).is_ok());
                assert!(matches!(
                    validate_arena_tier_budget(profile, kind, limit + 1),
                    Err(ArenaError::VramTierExceeded { .. })
                ));
                sum += limit;
            }
            assert!(sum <= (profile.max_vram_mb() as u64) * BYTES_PER_MIB);
        }

        for target in PlatformRenderTarget::ALL {
            let (w, h, entry_bytes, slots) = platform_reservoir_ring_spec(target);
            let ring_bytes =
                checked_reservoir_ring_bytes(w, h, entry_bytes, slots).expect("ring fits u64");
            assert!(
                validate_arena_tier_budget(
                    target.to_pathtrace_profile(),
                    GpuArenaKind::RestirReservoirRing,
                    ring_bytes
                )
                .is_ok()
            );
        }
    }

    #[test]
    fn hosiery_uniform_alignment_audit_passes_all_weaves() {
        let audit = audit_hosiery_uniform_alignment();
        assert_eq!(audit.block_size_bytes, 48);
        assert_eq!(audit.required_alignment_bytes, 16);
        assert!(audit.size_is_aligned);
        assert_eq!(audit.verified_weave_count, 4);
        assert!(audit.arena_alloc_aligned);
        assert!(audit.all_padding_zeroed);
    }

    #[test]
    fn three_hundred_frame_soak_shows_zero_leak_and_zero_growth() {
        let soak = run_multi_frame_soak(300).expect("soak succeeds");
        assert_eq!(soak.frame_count, 300);
        assert_eq!(soak.total_allocs, soak.total_frees);
        assert_eq!(soak.high_water_growth_bytes, 0);
        assert_eq!(soak.end_live_bytes, 0);
        assert!(soak.conservation_verified);
        assert!(soak.zero_leak_verified);
        assert!(soak.zero_growth_verified);
    }

    #[test]
    fn showcase_report_passes_all_platforms_and_is_deterministic() {
        let first = run_gpu_arena_verifier_showcase();
        let second = run_gpu_arena_verifier_showcase();

        assert_eq!(first, second);
        assert_ne!(first.report_digest, 0);
        assert!(first.all_passed);
        assert_eq!(first.platforms.len(), 3);
        assert_eq!(first.platforms[0].pass_count, 10);
        assert_eq!(first.platforms[1].pass_count, 8);
        assert_eq!(first.platforms[2].pass_count, 7);
        assert!(first.platforms[2].webgpu_compatible);
        assert!(first.platforms[0].nrc_budget_bytes > 0);
        assert_eq!(first.platforms[1].nrc_budget_bytes, 0);
        assert_eq!(first.platforms[2].nrc_budget_bytes, 0);
    }

    #[test]
    fn serde_roundtrips_for_handles_allocator_and_audit_report() {
        let mut arena =
            GpuArenaAllocator::new(GpuArenaKind::StagingUploadRing, 512, 4).expect("arena");
        let handle = arena.alloc(48, 16, false).expect("handle");

        let handle_json = serde_json::to_string(&handle).expect("serialize handle");
        let handle_restored: GpuResourceHandle =
            serde_json::from_str(&handle_json).expect("deserialize handle");
        assert_eq!(handle, handle_restored);

        let arena_json = serde_json::to_string(&arena).expect("serialize arena");
        let mut arena_restored: GpuArenaAllocator =
            serde_json::from_str(&arena_json).expect("deserialize arena");
        assert_eq!(arena, arena_restored);
        arena_restored.free(handle_restored).expect("free restored");
        assert_eq!(arena_restored.live_bytes(), 0);

        let report = run_gpu_arena_verifier_showcase();
        let report_json = serde_json::to_string(&report).expect("serialize report");
        let report_restored: GpuArenaAuditReport =
            serde_json::from_str(&report_json).expect("deserialize report");
        assert_eq!(report, report_restored);
    }

    #[test]
    fn gpu_arena_kind_labels_and_alignments_are_valid() {
        for kind in GpuArenaKind::ALL {
            assert!(!kind.label().is_empty());
            assert!(is_valid_alignment(kind.default_alignment()));
        }
        assert_eq!(profile_label(TargetProfile::Desktop60Hz), "desktop_60hz");
        assert_eq!(profile_label(TargetProfile::Desktop120Hz), "desktop_120hz");
        assert_eq!(profile_label(TargetProfile::Handheld60Hz), "handheld_60hz");
        assert_eq!(
            profile_label(TargetProfile::MobileWebGpu30Hz),
            "mobile_webgpu_30hz"
        );
    }
}
