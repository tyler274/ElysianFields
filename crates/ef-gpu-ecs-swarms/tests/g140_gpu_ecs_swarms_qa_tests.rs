#![forbid(unsafe_code)]

use core::mem::{align_of, size_of};

use ef_gpu_ecs_swarms::{
    ArchetypeKind, BankSelector, CompactTokenBucket, DenseEntityIndex, EntityId,
    FRAME_STAT_FLAG_CAPTURE_READY, FRAME_STAT_FLAG_COMPACTED, FRAME_STAT_FLAG_SYNC_BARRIER,
    FRAME_STAT_GPU_ALIGN, FRAME_STAT_GPU_BYTES, FrameStatGpu, FrameStatRing,
    GPU_SWARM_DISPATCH_PLAN_BYTES, GpuSubEcs, GpuSwarmDispatchPlan, MAX_COMPACTION_BUCKETS,
    MAX_TOKENS_PER_BUCKET, MassiveSwarmError, ParallelSchedulerConfig, PingPongSlotPair,
    SHOWCASE_SOAK_FRAMES, SWARM_FRAME_STAT_GPU_BYTES, SWARM_INSTANCE_GPU_BYTES, SpawnParams,
    SwarmError, SwarmFrameStatGpu, SwarmInstanceGpu, TokenSwarmWorkItem,
    are_ping_pong_slots_disjoint, audit_swarm_arena_conservation, batch_remove_from_bucket,
    execute_tokens_serial, fold_token_buckets, ping_pong_swap, plan_bucket_batch_dispatch,
    plan_massive_swarm_dispatch, reduce_ordered_digest, run_gpu_ecs_swarm_showcase,
    unfold_token_bucket, validate_ping_pong_compaction_step,
};

#[test]
fn entity_capacity_bounds_and_rollback_on_table_overflow() {
    let mut ecs = GpuSubEcs::new([2, 1, 1, 1], 4).expect("valid fixed sub-ecs");

    let t0 = ecs
        .spawn(
            ArchetypeKind::TokenSwarm,
            SpawnParams::new([0.0, 0.0, 0.0], [0.0; 3], 5.0, 10),
        )
        .expect("token 0");
    let t1 = ecs
        .spawn(
            ArchetypeKind::TokenSwarm,
            SpawnParams::new([1.0, 0.0, 0.0], [0.0; 3], 5.0, 11),
        )
        .expect("token 1");

    let avail_before = ecs.entity_index().available_slots();
    assert_eq!(
        ecs.spawn(
            ArchetypeKind::TokenSwarm,
            SpawnParams::new([2.0, 0.0, 0.0], [0.0; 3], 5.0, 12),
        ),
        Err(SwarmError::TableCapacityExceeded {
            archetype: ArchetypeKind::TokenSwarm,
            capacity: 2,
        })
    );
    // Failed spawn must roll back the allocated dense entity slot.
    assert_eq!(ecs.entity_index().available_slots(), avail_before);

    let _v0 = ecs
        .spawn(
            ArchetypeKind::VfxAuraParticle,
            SpawnParams::new([0.0; 3], [0.0; 3], 5.0, 20),
        )
        .expect("vfx 0");
    let _f0 = ecs
        .spawn(
            ArchetypeKind::FoilBurstShard,
            SpawnParams::new([0.0; 3], [0.0; 3], 5.0, 30),
        )
        .expect("foil 0");
    assert_eq!(
        ecs.spawn(
            ArchetypeKind::StrandProxy,
            SpawnParams::new([0.0; 3], [0.0; 3], 5.0, 40),
        ),
        Err(SwarmError::EntityPoolExhausted { max_entities: 4 })
    );

    assert!(matches!(
        ecs.lookup(EntityId {
            index: 99,
            generation: 1
        }),
        Err(SwarmError::InvalidEntity {
            entity_index: 99,
            generation: 1
        })
    ));

    let mut idx = DenseEntityIndex::new(1).expect("index size 1");
    let first = idx.allocate(ArchetypeKind::TokenSwarm, 0).expect("alloc 1");
    let _ = idx.mark_dead_checked(first).expect("mark dead");
    idx.reclaim_dead_checked(first.index).expect("reclaim");
    let second = idx
        .allocate(ArchetypeKind::StrandProxy, 0)
        .expect("alloc 2");
    assert_eq!(second.generation, 2);
    assert!(matches!(
        idx.lookup(first),
        Err(SwarmError::InvalidEntity { generation: 1, .. })
    ));

    assert!(ecs.lookup(t0).is_ok());
    assert!(ecs.lookup(t1).is_ok());
    assert_eq!(ecs.total_live_entities(), 4);
}

#[test]
fn ping_pong_compaction_conservation_and_token_bucket_bounds() {
    assert_eq!(
        ping_pong_swap(BankSelector::BankA),
        (BankSelector::BankA, BankSelector::BankB)
    );
    assert_eq!(
        ping_pong_swap(BankSelector::BankB),
        (BankSelector::BankB, BankSelector::BankA)
    );

    let disjoint_same_bank = PingPongSlotPair {
        read_bank: 0,
        write_bank: 0,
        read_offset: 0,
        write_offset: 16,
        slot_capacity: 16,
    };
    assert!(are_ping_pong_slots_disjoint(&disjoint_same_bank));
    assert!(validate_ping_pong_compaction_step(&disjoint_same_bank, 12, 7, 5).is_ok());
    assert_eq!(
        validate_ping_pong_compaction_step(&disjoint_same_bank, 12, 7, 4),
        Err(MassiveSwarmError::ConservationMismatch {
            live_in: 12,
            live_out: 7,
            reclaimed: 4,
        })
    );
    assert_eq!(
        validate_ping_pong_compaction_step(&disjoint_same_bank, 17, 17, 0),
        Err(MassiveSwarmError::SlotCapacityExceeded {
            count: 17,
            capacity: 16,
        })
    );

    let overlapping = PingPongSlotPair {
        read_bank: 0,
        write_bank: 0,
        read_offset: 0,
        write_offset: 15,
        slot_capacity: 16,
    };
    assert!(!are_ping_pong_slots_disjoint(&overlapping));
    assert_eq!(
        validate_ping_pong_compaction_step(&overlapping, 8, 8, 0),
        Err(MassiveSwarmError::OverlappingPingPongSlots)
    );

    // Fold/unfold/batch-remove enforce exact conservation and 65_536 cap.
    let mut dst = CompactTokenBucket::new(1, MAX_TOKENS_PER_BUCKET - 10).expect("dst");
    let mut src = CompactTokenBucket::new(2, 11).expect("src");
    assert_eq!(
        fold_token_buckets(&mut dst, &mut src),
        Err(MassiveSwarmError::BucketOverflow {
            attempted: u64::from(MAX_TOKENS_PER_BUCKET) + 1,
            cap: MAX_TOKENS_PER_BUCKET,
        })
    );
    assert_eq!(dst.count, MAX_TOKENS_PER_BUCKET - 10);
    assert_eq!(src.count, 11);

    let mut small = CompactTokenBucket::new(3, 10).expect("small");
    assert_eq!(fold_token_buckets(&mut dst, &mut small), Ok(10));
    assert_eq!(dst.count, MAX_TOKENS_PER_BUCKET);
    assert_eq!(small.count, 0);

    let split = unfold_token_bucket(&mut dst, 256, 4).expect("split");
    assert_eq!(split.count, 256);
    assert_eq!(dst.count, MAX_TOKENS_PER_BUCKET - 256);
    assert!(matches!(
        batch_remove_from_bucket(&mut dst, MAX_TOKENS_PER_BUCKET),
        Err(MassiveSwarmError::InvalidTokenCount { .. })
    ));

    let too_many = vec![
        CompactTokenBucket {
            bucket_id: 0,
            count: 1
        };
        MAX_COMPACTION_BUCKETS + 1
    ];
    assert_eq!(
        plan_bucket_batch_dispatch(&too_many),
        Err(MassiveSwarmError::TooManyBuckets {
            count: MAX_COMPACTION_BUCKETS + 1,
            max: MAX_COMPACTION_BUCKETS,
        })
    );
    let zero_plan = plan_massive_swarm_dispatch(0, 64).expect("zero plan");
    assert!(zero_plan.skip_zero_work);
    assert_eq!(zero_plan.groups_x, 0);
    assert_eq!(
        plan_massive_swarm_dispatch(10, 0),
        Err(MassiveSwarmError::ZeroWorkgroupSize)
    );

    // Multi-frame GpuSubEcs compaction preserves live_out + reclaimed == live_in.
    let mut ecs = GpuSubEcs::new([16, 4, 4, 4], 32).expect("ecs");
    let mut ids = Vec::new();
    for i in 0..10_u32 {
        ids.push(
            ecs.spawn(
                ArchetypeKind::TokenSwarm,
                SpawnParams::new([i as f32, 0.5, 0.0], [0.0; 3], 10.0, i),
            )
            .expect("spawn"),
        );
    }
    for &id in ids.iter().step_by(2) {
        ecs.delete_logical(id).expect("delete even");
    }
    let summary = ecs.compact_all().expect("compact")[ArchetypeKind::TokenSwarm.index()];
    assert_eq!(summary.read_count_before, 10);
    assert_eq!(summary.write_count_after, 5);
    assert_eq!(summary.reclaimed_count, 5);
    assert_eq!(
        summary.write_count_after + summary.reclaimed_count,
        summary.read_count_before
    );
    let barrier = ecs.sync_barrier().expect("sync");
    assert_eq!(barrier.reclaimed_entities, 5);
    assert_eq!(barrier.reconciled_entities, 5);
}

#[test]
fn framestat_gpu_48b_layout_alignment_and_ring_wrap() {
    assert_eq!(FRAME_STAT_GPU_BYTES, 48);
    assert_eq!(FRAME_STAT_GPU_ALIGN, 16);
    assert_eq!(size_of::<FrameStatGpu>(), 48);
    assert_eq!(SWARM_FRAME_STAT_GPU_BYTES, 48);
    assert_eq!(size_of::<SwarmFrameStatGpu>(), 48);
    assert_eq!(align_of::<SwarmFrameStatGpu>(), 16);
    assert_eq!(size_of::<SwarmInstanceGpu>(), SWARM_INSTANCE_GPU_BYTES);
    assert_eq!(align_of::<SwarmInstanceGpu>(), 16);
    assert_eq!(
        size_of::<GpuSwarmDispatchPlan>(),
        GPU_SWARM_DISPATCH_PLAN_BYTES
    );
    assert_eq!(align_of::<GpuSwarmDispatchPlan>(), 16);

    let mut ring = FrameStatRing::new(3).expect("ring cap 3");
    for frame in 0..5_u32 {
        let stat = FrameStatGpu {
            frame_index: frame,
            token_live: 100 + frame,
            vfx_live: 200 + frame,
            foil_live: 10,
            strand_live: 5,
            spawned_count: 2,
            reclaimed_count: 1,
            dispatched_groups: 8,
            skipped_dispatches: 0,
            cpu_overhead_bps: 90,
            sync_epoch: frame / 2,
            flags: FRAME_STAT_FLAG_COMPACTED
                | if frame == 4 {
                    FRAME_STAT_FLAG_SYNC_BARRIER
                } else {
                    0
                },
        };
        assert_eq!(FrameStatGpu::from_le_bytes(stat.to_le_bytes()), stat);
        let _ = ring.push(stat);
    }

    assert_eq!(ring.len(), 3);
    assert_eq!(ring.byte_len(), 3 * FRAME_STAT_GPU_BYTES);
    let captured = ring.bulk_readback_at_capture();
    assert_eq!(captured.len(), 3);
    assert_eq!(ring.bulk_readback_calls(), 1);
    assert_eq!(captured[0].frame_index, 2);
    assert_eq!(captured[1].frame_index, 3);
    assert_eq!(captured[2].frame_index, 4);
    assert!(
        captured
            .iter()
            .all(|r| (r.flags & FRAME_STAT_FLAG_CAPTURE_READY) != 0)
    );

    let audit = audit_swarm_arena_conservation(16_384, 4_096, 16, 8).expect("arena audit");
    assert!(audit.conservation_verified);
    assert_eq!(audit.end_live_bytes, 0);
    assert_eq!(audit.leaked_bytes, 0);
}

#[test]
fn deterministic_cpu_reference_parity_and_showcase_digest() {
    let cfg = ParallelSchedulerConfig::default();
    let mut base_items: Vec<TokenSwarmWorkItem> = (0..12_u64)
        .map(|id| TokenSwarmWorkItem {
            entity_id: id + 100,
            pos: [(id as f32) * 0.25, 0.5, -(id as f32) * 0.1],
            vel: [0.2, 1.0, -0.3],
            power: 1,
            toughness: 1,
            alive: id % 5 != 0,
            tapped: id % 3 == 0,
            visible: false,
        })
        .collect();

    let mut reversed_items = base_items.clone();
    reversed_items.reverse();

    let digest_a = execute_tokens_serial(&mut base_items, &cfg);
    let digest_b = execute_tokens_serial(&mut reversed_items, &cfg);
    assert_eq!(digest_a, digest_b);
    assert_eq!(base_items.len(), reversed_items.len());
    assert_eq!(digest_a.item_count, 12);

    let mut entries = [(99_u64, digest_a.ordered_digest), (1_u64, 42_u64)];
    let mut entries_rev = [(1_u64, 42_u64), (99_u64, digest_a.ordered_digest)];
    let re_reduced_a = reduce_ordered_digest(&mut entries);
    let re_reduced_b = reduce_ordered_digest(&mut entries_rev);
    assert_eq!(re_reduced_a, re_reduced_b);
    assert_ne!(re_reduced_a, 0);

    let report_a = run_gpu_ecs_swarm_showcase().expect("showcase a");
    let report_b = run_gpu_ecs_swarm_showcase().expect("showcase b");
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.soak_frames, SHOWCASE_SOAK_FRAMES);
    assert_eq!(report_a.frame_stat_record_bytes, FRAME_STAT_GPU_BYTES);
    assert_eq!(report_a.bulk_readback_calls, 1);
    assert!(report_a.arena_audit.conservation_verified);
}
