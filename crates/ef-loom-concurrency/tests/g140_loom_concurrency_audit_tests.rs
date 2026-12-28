#![forbid(unsafe_code)]

use ef_loom_concurrency::{
    CurrencyWarsEscrowAuction, GpuFrameRing, GpuHandoffError, SeatCommand, SeatCommandQueue,
};

#[test]
fn gpu_ring_rejects_oversized_power_of_two_capacity() {
    let huge = 1_usize << 21;
    assert_eq!(
        GpuFrameRing::new(huge, 1).unwrap_err(),
        GpuHandoffError::CapacityMustBePowerOfTwo(huge)
    );
}

#[test]
fn net_queue_caps_initial_preallocation_for_extreme_capacity() {
    let q = SeatCommandQueue::new(1, usize::MAX).expect("must not OOM on extreme capacity");
    assert_eq!(q.capacity(), usize::MAX);
    q.try_enqueue(SeatCommand::new(1, 1, 7)).expect("enqueue");
    assert_eq!(q.try_dequeue().expect("dequeue").seq, 1);
}

#[test]
fn escrow_auction_conserves_gold_on_self_raise_and_near_u32_max() {
    let auction = CurrencyWarsEscrowAuction::new([500, 500, 0, 0]);
    let initial = auction.snapshot().total_gold();
    assert_eq!(initial, 1_000);

    let after_s0 = auction.place_bid(0, 100).expect("s0 bid 100");
    assert_eq!(after_s0.total_gold(), initial);
    assert_eq!(after_s0.wallets[0], 400);
    assert_eq!(after_s0.escrowed[0], 100);

    let after_raise = auction.place_bid(0, 250).expect("s0 raise 250");
    assert_eq!(after_raise.total_gold(), initial);
    assert_eq!(after_raise.wallets[0], 250);
    assert_eq!(after_raise.escrowed[0], 250);

    let after_s1 = auction.place_bid(1, 300).expect("s1 bid 300");
    assert_eq!(after_s1.total_gold(), initial);
    assert_eq!(after_s1.wallets[0], 500);
    assert_eq!(after_s1.escrowed[0], 0);
    assert_eq!(after_s1.wallets[1], 200);
    assert_eq!(after_s1.escrowed[1], 300);

    let settled = auction.settle();
    assert_eq!(settled.total_gold(), initial);
    assert_eq!(settled.bank, 300);

    // Near u32::MAX conservation check.
    let max_auction = CurrencyWarsEscrowAuction::new([u32::MAX, u32::MAX, u32::MAX, u32::MAX]);
    let total_max = max_auction.snapshot().total_gold();
    assert_eq!(total_max, 4 * u64::from(u32::MAX));
    let bid_max = max_auction.place_bid(0, u32::MAX).expect("max bid");
    assert_eq!(bid_max.total_gold(), total_max);
    assert_eq!(bid_max.wallets[0], 0);
    assert_eq!(bid_max.escrowed[0], u32::MAX);
}
