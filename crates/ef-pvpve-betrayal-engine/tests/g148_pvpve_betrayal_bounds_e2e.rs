#![forbid(unsafe_code)]
//! E2E tests for PvPvE betrayal escrow settlement, unanimous Ante opt-in gate,
//! protected-asset immunity, and self-betrayal/overflow/bounds safety.

use ef_pvpve_betrayal_engine::{
    BETRAYAL_REPUTATION_PENALTY, DEFAULT_STARTING_REPUTATION, EscrowSettlementError,
    EscrowSlotClass, SeatEscrowLedger, resolve_loot_attempt_pure, settle_pod_betrayal_escrow,
    simulate_pvpve_raccoon_betrayal,
};

#[test]
fn pvpve_escrow_enforces_unanimous_ante_gate_and_protected_asset_immunity() {
    let mut seats = [
        SeatEscrowLedger::new(0),
        SeatEscrowLedger::new(1),
        SeatEscrowLedger::new(2),
        SeatEscrowLedger::new(3),
    ];
    for (idx, seat) in seats.iter_mut().enumerate() {
        seat.banked_stash_units = 500;
        seat.learned_designs_count = 12;
        seat.pending_satchel_units = 100;
        seat.ante_opt_in = idx < 3; // Only 3/4 opted in.
    }

    // Non-unanimous Ante request must fail closed!
    let err = settle_pod_betrayal_escrow("sess-non-unanimous", true, None, 0, seats)
        .expect_err("non-unanimous ante rejected");
    assert_eq!(
        err,
        EscrowSettlementError::NonUnanimousAnteOptIn {
            opted_in_seats: 3,
            required_seats: 4,
        }
    );

    // Invalid betrayer seat index (>= 4) must fail closed!
    seats[3].ante_opt_in = true;
    let err_idx = settle_pod_betrayal_escrow("sess-bad-seat", true, Some(4), 0, seats)
        .expect_err("invalid betrayer seat rejected");
    assert_eq!(
        err_idx,
        EscrowSettlementError::BetrayerOutOfRange { seat_index: 4 }
    );

    // Protected slots NEVER allow looting even when huge amounts are requested.
    for protected in [
        EscrowSlotClass::StarterDeckProtected,
        EscrowSlotClass::BankedStashProtected,
        EscrowSlotClass::LearnedDesignProtected,
    ] {
        let res = resolve_loot_attempt_pure(protected, u32::MAX, u32::MAX);
        assert_eq!(res.units_looted, 0);
        assert!(res.blocked_by_protection);
    }
    let volatile = resolve_loot_attempt_pure(EscrowSlotClass::RaidSatchelPending, 50, u32::MAX);
    assert_eq!(volatile.units_looted, 50);
    assert!(!volatile.blocked_by_protection);

    // Valid unanimous Ante settlement with seat 1 betraying and seat 2 failing extraction.
    let receipt_a = settle_pod_betrayal_escrow("sess-valid", true, Some(1), 1 << 2, seats)
        .expect("valid settlement A");
    let receipt_b = settle_pod_betrayal_escrow("sess-valid", true, Some(1), 1 << 2, seats)
        .expect("valid settlement B");
    assert_eq!(receipt_a, receipt_b);
    assert!(receipt_a.ante_active);
    assert!(receipt_a.loot_conserved);
    assert_eq!(receipt_a.total_starter_cards_lost, 0);
    assert_eq!(receipt_a.total_banked_stash_lost, 0);
    assert_eq!(receipt_a.total_learned_designs_lost, 0);
    assert_eq!(
        receipt_a.betrayer_reputation_penalty_applied,
        BETRAYAL_REPUTATION_PENALTY
    );
    assert_eq!(
        receipt_a.post_seats[1].reputation_score,
        DEFAULT_STARTING_REPUTATION - BETRAYAL_REPUTATION_PENALTY
    );
}

#[test]
fn pvpve_raccoon_betrayal_simulation_conserves_economy_across_all_branches() {
    for seed in [0u64, 256, 512, 1024] {
        let rep_a = simulate_pvpve_raccoon_betrayal(seed);
        let rep_b = simulate_pvpve_raccoon_betrayal(seed);
        assert_eq!(rep_a, rep_b);
        assert!(rep_a.economy_conserved);
        assert_eq!(rep_a.player_count, 4);
    }
}
