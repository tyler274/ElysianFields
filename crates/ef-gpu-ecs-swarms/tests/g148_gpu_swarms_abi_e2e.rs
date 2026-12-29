//! G148.48 E2E tests for `ef-gpu-ecs-swarms`: 48-byte `FrameStatGpu` ABI
//! parity, ping-pong compaction disjointness and conservation, and overflow-safe
//! indirect dispatch bounds.

#![forbid(unsafe_code)]

use ef_gpu_ecs_swarms::{
    FRAME_STAT_FLAG_COMPACTED, FRAME_STAT_GPU_ALIGN, FRAME_STAT_GPU_BYTES, FrameStatGpu,
    MassiveSwarmError, PingPongSlotPair, WORKGROUP_SIZE_1D, overflow_safe_dispatch_groups,
    validate_ping_pong_compaction_step,
};

#[test]
fn frame_stat_gpu_48_byte_abi_and_ping_pong_compaction_invariants_hold() {
    const { assert!(FRAME_STAT_GPU_BYTES == 48) };
    const { assert!((FRAME_STAT_GPU_BYTES as u64).is_multiple_of(FRAME_STAT_GPU_ALIGN)) };

    let stat = FrameStatGpu {
        frame_index: 7,
        token_live: 1024,
        vfx_live: 2048,
        foil_live: 256,
        strand_live: 128,
        spawned_count: 32,
        reclaimed_count: 16,
        dispatched_groups: 64,
        skipped_dispatches: 1,
        cpu_overhead_bps: 90,
        sync_epoch: 3,
        flags: FRAME_STAT_FLAG_COMPACTED,
    };
    let bytes = stat.to_le_bytes();
    assert_eq!(bytes.len(), 48);
    assert_eq!(FrameStatGpu::from_le_bytes(bytes), stat);

    let disjoint = PingPongSlotPair {
        read_bank: 0,
        write_bank: 1,
        read_offset: 0,
        write_offset: 0,
        slot_capacity: 512,
    };
    assert!(validate_ping_pong_compaction_step(&disjoint, 200, 180, 20).is_ok());
    assert!(validate_ping_pong_compaction_step(&disjoint, 200, 180, 19).is_err());

    let overlap = PingPongSlotPair {
        read_bank: 0,
        write_bank: 0,
        read_offset: 10,
        write_offset: 20,
        slot_capacity: 50,
    };
    assert_eq!(
        validate_ping_pong_compaction_step(&overlap, 10, 10, 0),
        Err(MassiveSwarmError::OverlappingPingPongSlots)
    );

    assert_eq!(overflow_safe_dispatch_groups(0, WORKGROUP_SIZE_1D), Some(0));
    assert_eq!(overflow_safe_dispatch_groups(10, 0), None);
    assert!(overflow_safe_dispatch_groups(u32::MAX, WORKGROUP_SIZE_1D).is_some());
}
