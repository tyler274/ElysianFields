//! G143 QA tests for `ef-gpu-ecs-swarms` indirect compute/draw argument
//! encoding, zero-work skipping, and ping-pong bank compaction invariants.

#![forbid(unsafe_code)]

use ef_gpu_ecs_swarms::{
    BankSelector, CompactTokenBucket, DispatchIndirectArgs, DrawIndirectArgs,
    MAX_TOKENS_PER_BUCKET, MassiveSwarmError, PingPongSlotPair, WORKGROUP_SIZE_1D,
    are_ping_pong_slots_disjoint, ceil_div_checked, fold_token_buckets, ping_pong_swap,
    plan_bucket_batch_dispatch, validate_ping_pong_compaction_step,
};

#[test]
fn indirect_compute_and_draw_args_roundtrip_and_skip_zero_work() {
    assert_eq!(ceil_div_checked(0, WORKGROUP_SIZE_1D), Some(0));
    assert_eq!(ceil_div_checked(1, 0), None);
    assert_eq!(ceil_div_checked(u32::MAX, 64), Some(67_108_864));

    let empty_compute = DispatchIndirectArgs::for_compute_1d(0, WORKGROUP_SIZE_1D).expect("ok");
    assert!(empty_compute.is_skipped());
    assert!(DispatchIndirectArgs::for_compute_1d(64, 0).is_err());

    let live_compute = DispatchIndirectArgs::for_compute_1d(1_000, WORKGROUP_SIZE_1D).expect("ok");
    assert!(!live_compute.is_skipped());
    assert_eq!(
        DispatchIndirectArgs::from_le_bytes(live_compute.to_le_bytes()),
        live_compute
    );

    let empty_draw = DrawIndirectArgs::for_instanced(0, 6);
    assert!(empty_draw.is_skipped());
    let live_draw = DrawIndirectArgs::for_instanced(256, 6);
    assert!(!live_draw.is_skipped());
    assert_eq!(live_draw.instance_count, 256);
}

#[test]
fn ping_pong_swap_disjointness_and_bucket_conservation_guards() {
    assert_eq!(
        ping_pong_swap(BankSelector::BankA),
        (BankSelector::BankA, BankSelector::BankB)
    );
    assert_eq!(
        ping_pong_swap(BankSelector::BankB),
        (BankSelector::BankB, BankSelector::BankA)
    );

    let overlapping = PingPongSlotPair {
        read_bank: 0,
        write_bank: 0,
        read_offset: 16,
        write_offset: 32,
        slot_capacity: 64,
    };
    assert!(!are_ping_pong_slots_disjoint(&overlapping));
    assert!(matches!(
        validate_ping_pong_compaction_step(&overlapping, 10, 8, 2),
        Err(MassiveSwarmError::OverlappingPingPongSlots)
    ));

    let cross_bank = PingPongSlotPair {
        read_bank: 0,
        write_bank: 1,
        read_offset: 0,
        write_offset: 0,
        slot_capacity: 64,
    };
    assert!(are_ping_pong_slots_disjoint(&cross_bank));
    assert!(validate_ping_pong_compaction_step(&cross_bank, 32, 20, 12).is_ok());
    assert!(matches!(
        validate_ping_pong_compaction_step(&cross_bank, 32, 20, 11),
        Err(MassiveSwarmError::ConservationMismatch { .. })
    ));

    let mut dst = CompactTokenBucket::new(1, MAX_TOKENS_PER_BUCKET - 10).expect("ok");
    let mut src = CompactTokenBucket::new(2, 20).expect("ok");
    assert!(matches!(
        fold_token_buckets(&mut dst, &mut src),
        Err(MassiveSwarmError::BucketOverflow { .. })
    ));
    assert_eq!(dst.count, MAX_TOKENS_PER_BUCKET - 10);
    assert_eq!(src.count, 20);
}

#[test]
fn batch_dispatch_plan_rejects_oversized_batches_and_covers_all_tokens() {
    let buckets = vec![
        CompactTokenBucket::new(0, 100).expect("ok"),
        CompactTokenBucket::new(1, 200).expect("ok"),
    ];
    let (total, plan) = plan_bucket_batch_dispatch(&buckets).expect("plan ok");
    assert_eq!(total, 300);
    assert!(!plan.skip_zero_work);
    assert!(plan.total_invocations >= 300);

    let too_many = vec![CompactTokenBucket::new(0, 1).expect("ok"); 300];
    assert!(matches!(
        plan_bucket_batch_dispatch(&too_many),
        Err(MassiveSwarmError::TooManyBuckets { .. })
    ));
}
