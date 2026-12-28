#![forbid(unsafe_code)]

use ef_loom_concurrency::{
    CurrencyWarsEscrowAuction, GpuFrameRing, GpuFrameSlot, GpuHandoffError, HeelTurnViewPublisher,
    NetHandoffError, SeatCommand, SeatCommandQueue,
};

#[test]
fn gpu_frame_ring_rejects_bad_capacity_and_reclaims_cancelled_permits() {
    assert!(matches!(
        GpuFrameRing::new(0, 1),
        Err(GpuHandoffError::CapacityMustBePowerOfTwo(0))
    ));
    assert!(matches!(
        GpuFrameRing::new(3, 1),
        Err(GpuHandoffError::CapacityMustBePowerOfTwo(3))
    ));
    assert!(matches!(
        SeatCommandQueue::new(0, 0),
        Err(NetHandoffError::ZeroCapacity)
    ));

    let ring = GpuFrameRing::new(2, 1).expect("valid ring");
    let permit = ring.try_acquire_permit(128).expect("first permit");
    assert!(matches!(
        ring.try_acquire_permit(128),
        Err(GpuHandoffError::NoStagingPermits)
    ));
    drop(permit);

    let reclaimed = ring.try_acquire_permit(128).expect("reclaimed permit");
    reclaimed
        .commit(GpuFrameSlot::new(1, 10, 128))
        .expect("commit frame");
    let popped = ring.try_pop().expect("frame present");
    assert!(popped.is_intact());
    assert_eq!(ring.completed_fence(), 10);

    ring.close();
    assert!(matches!(
        ring.try_acquire_permit(64),
        Err(GpuHandoffError::Closed)
    ));

    let q = SeatCommandQueue::new(2, 1).expect("valid queue");
    q.try_enqueue(SeatCommand::new(2, 1, 7)).expect("enqueue");
    assert!(matches!(
        q.try_enqueue(SeatCommand::new(2, 2, 8)),
        Err(NetHandoffError::QueueFull { capacity: 1 })
    ));
    let drained = q.disconnect_and_drain();
    assert_eq!(drained.len(), 1);
    assert!(matches!(
        q.try_enqueue(SeatCommand::new(2, 3, 9)),
        Err(NetHandoffError::SeatDisconnected { seat_id: 2 })
    ));
}

#[test]
fn escrow_auction_conserves_gold_and_heel_turn_hides_betrayer_until_reveal() {
    let auction = CurrencyWarsEscrowAuction::new([100, 100, 100, 100]);
    let initial_total = auction.snapshot().total_gold();

    let _ = auction.place_bid(0, 40).expect("seat 0 bid");
    let _ = auction.place_bid(1, 60).expect("seat 1 outbids");
    assert!(auction.place_bid(2, 60).is_err());
    assert!(auction.place_bid(9, 70).is_err());
    let settled = auction.settle();
    assert!(settled.settled);
    assert_eq!(settled.highest_bidder, Some(1));
    assert_eq!(settled.bank, 60);
    assert_eq!(settled.total_gold(), initial_total);

    let pub_view = HeelTurnViewPublisher::new(50, 3);
    let hidden = pub_view.current_view();
    assert!(hidden.is_intact());
    assert!(!hidden.triggered);
    assert_eq!(hidden.revealed_betrayer, None);

    let revealed = pub_view.publish_reveal(20);
    assert!(revealed.is_intact());
    assert!(revealed.triggered);
    assert_eq!(revealed.revealed_betrayer, Some(3));
    assert_eq!(revealed.vault, 20);
}
