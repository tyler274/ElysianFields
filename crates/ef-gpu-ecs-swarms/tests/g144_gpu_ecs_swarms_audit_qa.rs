#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-gpu-ecs-swarms` covering non-finite velocity/life
//! sanitization in `SoaTable::step_all`, ping-pong slot disjointness, and
//! `FrameStatGpu` layout/alignment invariants.

use ef_gpu_ecs_swarms::{
    ArchetypeKind, FRAME_STAT_GPU_ALIGN, FRAME_STAT_GPU_BYTES, FrameStatGpu, PingPongSlotPair,
    SoaTable, SpawnParams, are_ping_pong_slots_disjoint, validate_ping_pong_compaction_step,
};

#[test]
fn step_all_sanitizes_non_finite_velocity_and_stages_poisoned_life_for_reclaim() {
    let mut table = SoaTable::new(ArchetypeKind::TokenSwarm, 4).expect("table");
    let poisoned = SpawnParams {
        pos: [f32::NAN, 1.0, 0.0],
        vel: [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
        lifetime_secs: f32::NAN,
        payload: 9,
        scale: 1.0,
    };
    let mut clean_life = poisoned;
    clean_life.lifetime_secs = 2.0;
    let row = table.push_checked(1, clean_life).expect("push");

    let metrics = table.step_all(0.016, -1.0, 10.0).expect("step");
    assert_eq!(metrics.boundary_clamps, 1);
    let snap = table.get_row(row).expect("row");
    assert!(snap.pos.iter().all(|v| v.is_finite()));
    assert!(snap.vel.iter().all(|v| v.is_finite()));
    assert_eq!(snap.vel, [0.0, 0.0, 0.0]);

    // Direct check: pushing an entity with NaN life stages alive_flag == 0 immediately.
    let row_nan_life = table.push_checked(2, poisoned).expect("push nan life");
    assert!(!table.get_row(row_nan_life).expect("row nan").alive);
}

#[test]
fn pingpong_disjointness_and_framestat_layout_invariants_hold() {
    assert_eq!(FRAME_STAT_GPU_BYTES, 48);
    assert_eq!(FRAME_STAT_GPU_ALIGN, 16);
    assert_eq!(FRAME_STAT_GPU_BYTES % (FRAME_STAT_GPU_ALIGN as usize), 0);

    let overlap = PingPongSlotPair {
        read_bank: 0,
        write_bank: 0,
        read_offset: 0,
        write_offset: 8,
        slot_capacity: 16,
    };
    assert!(!are_ping_pong_slots_disjoint(&overlap));
    assert!(validate_ping_pong_compaction_step(&overlap, 8, 6, 2).is_err());

    let disjoint = PingPongSlotPair {
        read_bank: 0,
        write_bank: 1,
        read_offset: 0,
        write_offset: 0,
        slot_capacity: 64,
    };
    assert!(are_ping_pong_slots_disjoint(&disjoint));
    assert!(validate_ping_pong_compaction_step(&disjoint, 40, 32, 8).is_ok());
    assert!(validate_ping_pong_compaction_step(&disjoint, 40, 32, 7).is_err());

    let stat = FrameStatGpu {
        frame_index: 5,
        token_live: 100,
        vfx_live: 200,
        foil_live: 50,
        strand_live: 25,
        spawned_count: 10,
        reclaimed_count: 4,
        dispatched_groups: 6,
        skipped_dispatches: 1,
        cpu_overhead_bps: 120,
        sync_epoch: 1,
        flags: 0x3,
    };
    assert_eq!(FrameStatGpu::from_le_bytes(stat.to_le_bytes()), stat);
    assert_eq!(stat.total_live(), 375);
}
