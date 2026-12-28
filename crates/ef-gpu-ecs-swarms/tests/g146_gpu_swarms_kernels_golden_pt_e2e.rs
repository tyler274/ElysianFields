#![forbid(unsafe_code)]
//! End-to-end invariant tests for `ef-gpu-ecs-swarms`:
//! extreme `1e25`/`f32::MAX`/`NaN`/`Inf` sanitization in SoA and parallel scheduler,
//! exact unit-norm preservation in `step_acoustic_ray_item`, `u32::MAX` dispatch
//! overflow safety, ping-pong disjointness, and token bucket conservation.

use ef_gpu_ecs_swarms::indirect::{
    DispatchIndirectArgs, FixedGpuSchedule, WORKGROUP_SIZE_1D, ceil_div_checked,
};
use ef_gpu_ecs_swarms::massive_token_swarm_compaction::{
    CompactTokenBucket, MAX_TOKENS_PER_BUCKET, PingPongSlotPair, are_ping_pong_slots_disjoint,
    fold_token_buckets, overflow_safe_dispatch_groups, plan_massive_swarm_dispatch,
    unfold_token_bucket, validate_ping_pong_compaction_step,
};
use ef_gpu_ecs_swarms::parallel_ecs_scheduler::{
    AcousticRayWorkItem, ParallelSchedulerConfig, TokenSwarmWorkItem, WetnessWorkItem,
    step_acoustic_ray_item, step_token_item, step_wetness_item,
};
use ef_gpu_ecs_swarms::soa_tables::{ArchetypeKind, SoaTable, SpawnParams};

#[test]
fn acoustic_ray_and_parallel_scheduler_handle_huge_vectors_and_non_finite() {
    // Regression guard: 1e25 / f32::MAX must normalize to unit length without collapsing to 0.
    for (dir, expected_len) in [
        ([1.0e25_f32, 0.0, 0.0], 1.0_f32),
        ([f32::MAX, f32::MAX, f32::MAX], 1.0_f32),
        ([0.0, 0.0, 0.0], 1.0_f32),
        ([f32::NAN, f32::INFINITY, f32::NEG_INFINITY], 1.0_f32),
    ] {
        let mut ray = AcousticRayWorkItem {
            entity_id: 1,
            origin: [1.0e25, f32::NAN, -1.0e25],
            dir,
            distance_m: 1.0e25,
            band_gain: [0.0; 3],
            perceptual_gain: 0.0,
        };
        step_acoustic_ray_item(&mut ray, 4);
        assert!(ray.dir.iter().all(|c| c.is_finite()));
        let len =
            (ray.dir[0] * ray.dir[0] + ray.dir[1] * ray.dir[1] + ray.dir[2] * ray.dir[2]).sqrt();
        assert!(
            (len - expected_len).abs() < 1.0e-5,
            "len={len} dir={:?}",
            ray.dir
        );
        assert!(
            ray.band_gain
                .iter()
                .all(|g| g.is_finite() && (0.0..=1.0).contains(g))
        );
        assert!(ray.perceptual_gain.is_finite() && (0.0..=1.0).contains(&ray.perceptual_gain));
    }

    let cfg = ParallelSchedulerConfig {
        dt_s: 1.0e25,
        gravity_y: -1.0e25,
        bound_radius_m: 1.0e25,
        rain_intensity: 1.0e25,
        drying_rate: 1.0e25,
        substeps: 2,
        ..ParallelSchedulerConfig::default()
    };
    let mut tok = TokenSwarmWorkItem {
        entity_id: 7,
        pos: [1.0e25, f32::NAN, -1.0e25],
        vel: [f32::MAX, f32::NEG_INFINITY, 1.0e25],
        power: 1,
        toughness: 1,
        alive: true,
        tapped: false,
        visible: true,
    };
    step_token_item(&mut tok, &cfg);
    assert!(tok.pos.iter().all(|c| c.is_finite()));
    assert!(tok.vel.iter().all(|c| c.is_finite()));

    let mut wet = WetnessWorkItem {
        entity_id: 9,
        sky_occlusion: -1.0,
        shoulder: f32::NAN,
        clavicle: f32::MAX,
        bodice: -5.0,
        skirt: f32::INFINITY,
        mean_wetness: f32::NAN,
    };
    step_wetness_item(&mut wet, &cfg);
    for v in [
        wet.shoulder,
        wet.clavicle,
        wet.bodice,
        wet.skirt,
        wet.mean_wetness,
    ] {
        assert!(v.is_finite() && (0.0..=1.0).contains(&v));
    }
}

#[test]
fn soa_step_and_indirect_dispatch_reject_zero_divisors_and_overflow() {
    let mut table = SoaTable::new(ArchetypeKind::TokenSwarm, 4).expect("soa table");
    table
        .push_checked(
            0,
            SpawnParams::new([1.0e25, f32::NAN, -1.0e25], [1.0e25, 0.0, 0.0], 10.0, 1),
        )
        .expect("push row");
    assert!(table.step_all(f32::NAN, 0.0, 10.0).is_err());
    assert!(table.step_all(-0.1, 0.0, 10.0).is_err());
    assert!(table.step_all(0.016, 0.0, 0.0).is_err());

    let metrics = table.step_all(0.016, -9.81, 20.0).expect("step finite");
    assert_eq!(metrics.live_count_guarded, 1);
    let row = table.get_row(0).expect("row 0");
    assert!(row.pos.iter().all(|c| c.is_finite()));
    assert!(row.vel.iter().all(|c| c.is_finite()));

    assert_eq!(ceil_div_checked(100, 0), None);
    assert_eq!(ceil_div_checked(0, WORKGROUP_SIZE_1D), Some(0));
    assert!(ceil_div_checked(u32::MAX, WORKGROUP_SIZE_1D).is_some());
    assert!(DispatchIndirectArgs::for_compute_1d(64, 0).is_err());

    let sched = FixedGpuSchedule::build_for_live_counts(0, [1024, 0, 0, 0], 0, [6, 0, 0, 0])
        .expect("schedule");
    assert!(sched.verify_stage_order());
    assert_eq!(sched.total_draw_instances, 1024);
}

#[test]
fn massive_swarm_bucket_conservation_and_ping_pong_disjointness() {
    let mut a = CompactTokenBucket::new(1, MAX_TOKENS_PER_BUCKET).expect("max bucket");
    let mut b = CompactTokenBucket::new(2, 1).expect("single bucket");
    assert!(fold_token_buckets(&mut a, &mut b).is_err());
    assert_eq!(a.count, MAX_TOKENS_PER_BUCKET);
    assert_eq!(b.count, 1);

    let split = unfold_token_bucket(&mut a, 128, 3).expect("split 128");
    assert_eq!(a.count + split.count, MAX_TOKENS_PER_BUCKET);
    assert!(unfold_token_bucket(&mut a, 0, 4).is_err());
    assert!(unfold_token_bucket(&mut b, 2, 5).is_err());

    let overlap = PingPongSlotPair {
        read_bank: 0,
        write_bank: 0,
        read_offset: 0,
        write_offset: 8,
        slot_capacity: 16,
    };
    assert!(!are_ping_pong_slots_disjoint(&overlap));
    assert!(validate_ping_pong_compaction_step(&overlap, 8, 8, 0).is_err());

    let disjoint = PingPongSlotPair {
        read_bank: 0,
        write_bank: 1,
        read_offset: 0,
        write_offset: 0,
        slot_capacity: 64,
    };
    assert!(validate_ping_pong_compaction_step(&disjoint, 40, 32, 8).is_ok());
    assert!(validate_ping_pong_compaction_step(&disjoint, 40, 32, 7).is_err());

    assert_eq!(overflow_safe_dispatch_groups(u32::MAX, 0), None);
    assert!(plan_massive_swarm_dispatch(u32::MAX, 0).is_err());
    let plan = plan_massive_swarm_dispatch(u32::MAX, WORKGROUP_SIZE_1D).expect("max dispatch");
    assert!(plan.total_invocations >= u64::from(u32::MAX));
}
