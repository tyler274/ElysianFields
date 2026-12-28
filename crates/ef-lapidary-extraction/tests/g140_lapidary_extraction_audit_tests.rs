#![forbid(unsafe_code)]
//! Regression tests for ef-lapidary-extraction audit fixes.

use std::collections::BTreeMap;

use ef_lapidary_extraction::{
    AnteError, AnteEscrow, AnteEscrowOutcome, AntePolicy, AnteProposal, IntaglioEscrowError,
    LockedEscrowPool, OpticalMetricsBps, OwnedCard, WagerEnforcement, WagerEnforcementKind,
    WagerStake, lock_ante_escrow_pool, settle_ante_escrow_pool,
};

#[test]
fn ante_escrow_lock_rejects_mismatched_stake_seat_key() {
    let mut stakes = BTreeMap::new();
    let _ = stakes.insert(
        0,
        WagerStake::new(
            0,
            vec![OwnedCard::earned_tradable(1, "card-a")],
            vec![],
            true,
        ),
    );
    // Place seat 2's stake under map key 1 to probe seat-key mismatch.
    let _ = stakes.insert(
        1,
        WagerStake::new(
            2,
            vec![OwnedCard::earned_tradable(2, "card-b")],
            vec![],
            true,
        ),
    );

    let proposal = AnteProposal {
        proposal_id: 77,
        enforcement: WagerEnforcement::PlayerNegotiated,
        policy: AntePolicy::enabled_with(vec![WagerEnforcementKind::PlayerNegotiated], 2),
        stakes,
        min_wagering_seats: 2,
    };

    let mut floors = BTreeMap::new();
    let _ = floors.insert(0, 1);
    let _ = floors.insert(1, 1);

    assert!(matches!(
        AnteEscrow::lock(proposal, &floors),
        Err(AnteError::NonUnanimousConsent { seat: 1 })
    ));
}

#[test]
fn settle_ante_escrow_pool_rejects_tampered_seat_count_without_panic() {
    let pool = lock_ante_escrow_pool(&[(0, 100, 20), (1, 100, 20)]).expect("lock");
    for bad_count in [0usize, 1, 5, usize::MAX] {
        let mut tampered: LockedEscrowPool = pool;
        tampered.seat_count = bad_count;
        let err = settle_ante_escrow_pool(&mut tampered, AnteEscrowOutcome::TieRefund);
        assert_eq!(
            err,
            Err(IntaglioEscrowError::InvalidSeatCount { count: bad_count })
        );
    }

    // Non-finite optical metrics sanitize cleanly to 0 BPS.
    let optics =
        OpticalMetricsBps::from_unit_f64(f64::NAN, f64::INFINITY, -5.0, 2.0, f64::NEG_INFINITY);
    assert_eq!(optics.iso_bps, 0);
    assert_eq!(optics.cos_bps, 0);
    assert_eq!(optics.fire_bps, 0);
    assert_eq!(optics.scintillation_bps, 10_000);
    assert_eq!(optics.windowing_penalty_bps, 0);
}
