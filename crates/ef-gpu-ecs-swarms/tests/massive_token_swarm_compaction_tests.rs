#![forbid(unsafe_code)]
//! Integration tests for `65_536`-token bucket folding conservation, disjoint
//! ping-pong slot bounds, and overflow-safe workgroup dispatch sizing.

use ef_gpu_ecs_swarms::{
    BankSelector, CompactTokenBucket, MASSIVE_SWARM_KANI_HARNESS_COUNT, MAX_TOKENS_PER_BUCKET,
    MassiveSwarmError, PingPongSlotPair, are_ping_pong_slots_disjoint, batch_remove_from_bucket,
    fold_token_buckets, overflow_safe_dispatch_groups, ping_pong_swap, plan_bucket_batch_dispatch,
    plan_massive_swarm_dispatch, unfold_token_bucket, validate_ping_pong_compaction_step,
};

#[test]
fn token_bucket_fold_unfold_and_batch_remove_conserve_exact_counts() {
    assert_eq!(MASSIVE_SWARM_KANI_HARNESS_COUNT, 2);
    let mut a = CompactTokenBucket::new(1, 40_000).expect("bucket a");
    let mut b = CompactTokenBucket::new(2, 25_536).expect("bucket b");
    assert_eq!(fold_token_buckets(&mut a, &mut b), Ok(25_536));
    assert_eq!(a.count, MAX_TOKENS_PER_BUCKET);
    assert_eq!(b.count, 0);

    // Overflow rejected cleanly without mutation.
    let mut extra = CompactTokenBucket::new(3, 1).expect("extra");
    assert_eq!(
        fold_token_buckets(&mut a, &mut extra),
        Err(MassiveSwarmError::BucketOverflow {
            attempted: u64::from(MAX_TOKENS_PER_BUCKET) + 1,
            cap: MAX_TOKENS_PER_BUCKET,
        })
    );
    assert_eq!(a.count, MAX_TOKENS_PER_BUCKET);
    assert_eq!(extra.count, 1);

    let split = unfold_token_bucket(&mut a, 12_000, 4).expect("split");
    assert_eq!(a.count + split.count, MAX_TOKENS_PER_BUCKET);
    assert!(unfold_token_bucket(&mut a, 0, 5).is_err());

    let rem = batch_remove_from_bucket(&mut a, 3_536).expect("remove");
    assert_eq!(rem, 50_000);
    assert!(batch_remove_from_bucket(&mut a, 50_001).is_err());
}

#[test]
fn ping_pong_slots_enforce_disjoint_banks_and_exact_conservation() {
    assert_eq!(
        ping_pong_swap(BankSelector::BankA),
        (BankSelector::BankA, BankSelector::BankB)
    );
    assert_eq!(
        ping_pong_swap(BankSelector::BankB),
        (BankSelector::BankB, BankSelector::BankA)
    );

    let cross_bank = PingPongSlotPair {
        read_bank: 0,
        write_bank: 1,
        read_offset: 0,
        write_offset: 0,
        slot_capacity: 65_536,
    };
    assert!(are_ping_pong_slots_disjoint(&cross_bank));
    assert!(validate_ping_pong_compaction_step(&cross_bank, 10_000, 8_500, 1_500).is_ok());
    assert!(matches!(
        validate_ping_pong_compaction_step(&cross_bank, 10_000, 8_500, 1_499),
        Err(MassiveSwarmError::ConservationMismatch { .. })
    ));

    let same_bank_overlap = PingPongSlotPair {
        read_bank: 0,
        write_bank: 0,
        read_offset: 0,
        write_offset: 128,
        slot_capacity: 256,
    };
    assert!(!are_ping_pong_slots_disjoint(&same_bank_overlap));
    assert_eq!(
        validate_ping_pong_compaction_step(&same_bank_overlap, 10, 10, 0),
        Err(MassiveSwarmError::OverlappingPingPongSlots)
    );

    let same_bank_disjoint = PingPongSlotPair {
        read_bank: 0,
        write_bank: 0,
        read_offset: 0,
        write_offset: 256,
        slot_capacity: 256,
    };
    assert!(are_ping_pong_slots_disjoint(&same_bank_disjoint));
}

#[test]
fn overflow_safe_dispatch_sizing_covers_zero_max_and_batches() {
    assert_eq!(overflow_safe_dispatch_groups(0, 64), Some(0));
    assert_eq!(overflow_safe_dispatch_groups(1, 64), Some(1));
    assert_eq!(overflow_safe_dispatch_groups(65_536, 64), Some(1_024));
    assert_eq!(
        overflow_safe_dispatch_groups(u32::MAX, 64),
        Some(67_108_864)
    );
    assert_eq!(overflow_safe_dispatch_groups(100, 0), None);

    let empty = plan_massive_swarm_dispatch(0, 64).expect("empty plan");
    assert!(empty.skip_zero_work);
    assert_eq!(empty.groups_x, 0);

    let buckets = [
        CompactTokenBucket::new(1, 65_536).expect("b1"),
        CompactTokenBucket::new(2, 65_536).expect("b2"),
    ];
    let (total, plan) = plan_bucket_batch_dispatch(&buckets).expect("batch plan");
    assert_eq!(total, 131_072);
    assert_eq!(plan.groups_x, 2_048);
    assert_eq!(plan.total_invocations, 131_072);
    assert!(!plan.skip_zero_work);
}
