//! G142 integration QA tests for `ef-gpu-ecs-swarms` covering 1,024+ token-swarm
//! scaling bounds, dispatch/workgroup alignment, ping-pong disjointness, bucket
//! conservation, non-finite transform/step guards, zero-leak arena audits, and
//! deterministic showcase digests.

#![forbid(unsafe_code)]

use ef_gpu_ecs_swarms::{
    ArchetypeKind, BankSelector, CompactTokenBucket, DispatchIndirectArgs, FRAME_STAT_GPU_BYTES,
    GpuSubEcs, MAX_COMPACTION_BUCKETS, MAX_CPU_OVERHEAD_BPS, MAX_TOKENS_PER_BUCKET,
    MassiveSwarmError, PingPongSlotPair, SoaTable, SpawnParams, SwarmError, WORKGROUP_SIZE_1D,
    are_ping_pong_slots_disjoint, batch_remove_from_bucket, fold_token_buckets, ping_pong_swap,
    plan_bucket_batch_dispatch, plan_massive_swarm_dispatch, run_gpu_ecs_swarm_showcase,
    unfold_token_bucket, validate_ping_pong_compaction_step,
};

#[test]
fn token_bucket_fold_unfold_remove_and_dispatch_bounds() {
    assert!(matches!(
        CompactTokenBucket::new(1, MAX_TOKENS_PER_BUCKET + 1),
        Err(MassiveSwarmError::BucketOverflow { .. })
    ));

    let mut dst = CompactTokenBucket::new(1, 40_000).expect("dst");
    let mut src = CompactTokenBucket::new(2, 25_536).expect("src");
    assert_eq!(fold_token_buckets(&mut dst, &mut src), Ok(25_536));
    assert_eq!(dst.count, MAX_TOKENS_PER_BUCKET);
    assert_eq!(src.count, 0);

    let mut extra = CompactTokenBucket::new(3, 1).expect("extra");
    assert!(matches!(
        fold_token_buckets(&mut dst, &mut extra),
        Err(MassiveSwarmError::BucketOverflow { .. })
    ));
    assert_eq!(dst.count, MAX_TOKENS_PER_BUCKET);
    assert_eq!(extra.count, 1);

    let split = unfold_token_bucket(&mut dst, 1_536, 4).expect("unfold");
    assert_eq!(split.count, 1_536);
    assert_eq!(dst.count, MAX_TOKENS_PER_BUCKET - 1_536);
    assert!(matches!(
        unfold_token_bucket(&mut dst, 0, 5),
        Err(MassiveSwarmError::InvalidTokenCount { .. })
    ));
    assert_eq!(batch_remove_from_bucket(&mut dst, 500), Ok(63_500));
    assert!(matches!(
        batch_remove_from_bucket(&mut dst, u32::MAX),
        Err(MassiveSwarmError::InvalidTokenCount { .. })
    ));

    // Dispatch sizing and zero-work skip.
    let zero_plan = plan_massive_swarm_dispatch(0, WORKGROUP_SIZE_1D).expect("zero plan");
    assert!(zero_plan.skip_zero_work);
    assert_eq!(zero_plan.groups_x, 0);
    assert_eq!(
        plan_massive_swarm_dispatch(1_024, 0),
        Err(MassiveSwarmError::ZeroWorkgroupSize)
    );
    let max_plan = plan_massive_swarm_dispatch(u32::MAX, WORKGROUP_SIZE_1D).expect("max plan");
    assert!(max_plan.total_invocations >= u64::from(u32::MAX));

    let too_many: Vec<CompactTokenBucket> = (0..=MAX_COMPACTION_BUCKETS)
        .map(|i| CompactTokenBucket {
            bucket_id: i as u32,
            count: 1,
        })
        .collect();
    assert!(matches!(
        plan_bucket_batch_dispatch(&too_many),
        Err(MassiveSwarmError::TooManyBuckets { .. })
    ));
}

#[test]
fn ping_pong_disjointness_conservation_and_non_finite_guards() {
    assert_eq!(
        ping_pong_swap(BankSelector::BankA),
        (BankSelector::BankA, BankSelector::BankB)
    );
    assert_eq!(
        ping_pong_swap(BankSelector::BankB),
        (BankSelector::BankB, BankSelector::BankA)
    );

    let overlap = PingPongSlotPair {
        read_bank: 0,
        write_bank: 0,
        read_offset: 0,
        write_offset: 32,
        slot_capacity: 64,
    };
    assert!(!are_ping_pong_slots_disjoint(&overlap));
    assert_eq!(
        validate_ping_pong_compaction_step(&overlap, 10, 10, 0),
        Err(MassiveSwarmError::OverlappingPingPongSlots)
    );

    let valid = PingPongSlotPair {
        read_bank: 0,
        write_bank: 1,
        read_offset: 0,
        write_offset: 0,
        slot_capacity: 2_048,
    };
    assert!(are_ping_pong_slots_disjoint(&valid));
    assert!(validate_ping_pong_compaction_step(&valid, 1_500, 1_200, 300).is_ok());
    assert!(matches!(
        validate_ping_pong_compaction_step(&valid, 1_500, 1_200, 299),
        Err(MassiveSwarmError::ConservationMismatch { .. })
    ));
    assert!(matches!(
        validate_ping_pong_compaction_step(&valid, 2_049, 2_049, 0),
        Err(MassiveSwarmError::SlotCapacityExceeded { .. })
    ));

    // Non-finite timestep/radius rejected; 1D dispatch args align cleanly.
    let mut table = SoaTable::new(ArchetypeKind::TokenSwarm, 4).expect("table");
    table
        .push_checked(0, SpawnParams::new([0.0; 3], [1.0, 0.0, 0.0], 5.0, 1))
        .expect("push");
    assert!(matches!(
        table.step_all(f32::NAN, -1.0, 10.0),
        Err(SwarmError::InvalidTimeStep { .. })
    ));
    assert!(matches!(
        table.step_all(0.016, f32::INFINITY, 10.0),
        Err(SwarmError::InvalidTimeStep { .. })
    ));
    assert!(matches!(
        table.step_all(0.016, -1.0, f32::NAN),
        Err(SwarmError::InvalidTimeStep { .. })
    ));
    let args = DispatchIndirectArgs::for_compute_1d(1_025, WORKGROUP_SIZE_1D).expect("args");
    assert_eq!(args.group_count_x, 17);
}

#[test]
fn massive_swarm_showcase_and_1200_token_ecs_are_deterministic_and_zero_leak() {
    let r1 = run_gpu_ecs_swarm_showcase().expect("showcase 1");
    let r2 = run_gpu_ecs_swarm_showcase().expect("showcase 2");
    assert_eq!(r1.report_digest, r2.report_digest);
    assert!(r1.peak_tokens >= 1_024);
    assert!(r1.peak_vfx_particles >= 2_048);
    assert!(r1.max_cpu_overhead_bps <= MAX_CPU_OVERHEAD_BPS);
    assert_eq!(r1.frame_stat_record_bytes, FRAME_STAT_GPU_BYTES);
    assert_eq!(r1.bulk_readback_calls, 1);
    assert_eq!(r1.arena_audit.end_live_bytes, 0);
    assert_eq!(r1.arena_audit.leaked_bytes, 0);
    assert!(r1.arena_audit.conservation_verified);

    let mut ecs = GpuSubEcs::new([1_500, 64, 64, 64], 2_000).expect("ecs");
    for i in 0..1_200_u32 {
        let _ = ecs
            .spawn(
                ArchetypeKind::TokenSwarm,
                SpawnParams::new([i as f32 * 0.01, 0.0, 0.0], [0.0; 3], 10.0, i),
            )
            .expect("spawn token");
    }
    assert_eq!(ecs.total_live_entities(), 1_200);
    let _ = ecs.compact_all().expect("compact");
    assert_eq!(ecs.total_live_entities(), 1_200);
}
