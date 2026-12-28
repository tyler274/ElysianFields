//! Integration tests for 4-seat PvPvE betrayal escrow safety invariants.

use ef_pvpve_betrayal_engine::{
    BETRAYAL_ESCROW_KANI_HARNESS_COUNT, BETRAYAL_REPUTATION_PENALTY, DEFAULT_STARTING_REPUTATION,
    ESCROW_SEAT_COUNT, EscrowSettlementError, EscrowSlotClass, SeatEscrowLedger,
    check_unanimous_ante_gate, compute_escrow_settlement_digest, resolve_loot_attempt_pure,
    settle_pod_betrayal_escrow,
};

fn sample_pod(ante_opt_in: bool) -> [SeatEscrowLedger; ESCROW_SEAT_COUNT] {
    [0u8, 1, 2, 3].map(|idx| SeatEscrowLedger {
        seat_index: idx,
        ante_opt_in,
        starter_cards_count: 100,
        banked_stash_units: 500 + u32::from(idx) * 10,
        learned_designs_count: 12 + u32::from(idx),
        pending_satchel_units: 80 + u32::from(idx) * 5,
        reputation_score: DEFAULT_STARTING_REPUTATION,
    })
}

#[test]
fn betrayal_isolates_pending_loot_from_protected_assets_and_penalizes_betrayer() {
    let pod = sample_pod(true);
    let receipt = settle_pod_betrayal_escrow("raid-escrow-01", true, Some(2), 0b0000, pod)
        .expect("unanimous ante pod settles cleanly");

    assert!(receipt.ante_active);
    assert_eq!(receipt.betrayer_seat, Some(2));
    assert_eq!(receipt.total_starter_cards_lost, 0);
    assert_eq!(receipt.total_banked_stash_lost, 0);
    assert_eq!(receipt.total_learned_designs_lost, 0);
    assert_eq!(receipt.total_pending_banked, 90);
    assert_eq!(receipt.total_pending_forfeited_failed, 0);
    assert_eq!(receipt.total_pending_looted_by_betrayal, 80 + 85 + 95);
    assert_eq!(receipt.total_pending_lost_or_looted, 80 + 85 + 95);
    assert!(receipt.loot_conserved);
    assert_eq!(
        receipt.betrayer_reputation_penalty_applied,
        BETRAYAL_REPUTATION_PENALTY
    );

    for (idx, after) in receipt.post_seats.iter().enumerate() {
        let before = pod[idx];
        assert_eq!(after.starter_cards_count, before.starter_cards_count);
        assert_eq!(after.learned_designs_count, before.learned_designs_count);
        assert_eq!(after.pending_satchel_units, 0);
        if idx == 2 {
            assert_eq!(
                after.banked_stash_units,
                before.banked_stash_units + before.pending_satchel_units
            );
            assert_eq!(
                after.reputation_score,
                DEFAULT_STARTING_REPUTATION - BETRAYAL_REPUTATION_PENALTY
            );
        } else {
            assert_eq!(after.banked_stash_units, before.banked_stash_units);
            assert_eq!(after.reputation_score, DEFAULT_STARTING_REPUTATION);
        }
    }

    let repeat = settle_pod_betrayal_escrow("raid-escrow-01", true, Some(2), 0b0000, pod)
        .expect("deterministic repeat settlement");
    assert_eq!(receipt.settlement_digest, repeat.settlement_digest);
    assert_eq!(BETRAYAL_ESCROW_KANI_HARNESS_COUNT, 2);
}

#[test]
fn non_unanimous_ante_gate_fails_closed_and_protected_slots_block_looting() {
    let mut pod = sample_pod(true);
    pod[3].ante_opt_in = false;
    assert!(!check_unanimous_ante_gate(&pod));

    let err = settle_pod_betrayal_escrow("raid-escrow-02", true, None, 0, pod)
        .expect_err("non-unanimous ante must fail closed");
    assert_eq!(
        err,
        EscrowSettlementError::NonUnanimousAnteOptIn {
            opted_in_seats: 3,
            required_seats: 4,
        }
    );

    let out_of_range = settle_pod_betrayal_escrow("raid-escrow-02", false, Some(4), 0, pod)
        .expect_err("betrayer seat >= 4 must fail closed");
    assert_eq!(
        out_of_range,
        EscrowSettlementError::BetrayerOutOfRange { seat_index: 4 }
    );

    for protected in [
        EscrowSlotClass::StarterDeckProtected,
        EscrowSlotClass::BankedStashProtected,
        EscrowSlotClass::LearnedDesignProtected,
    ] {
        let res = resolve_loot_attempt_pure(protected, 200, 150);
        assert_eq!(res.units_looted, 0);
        assert!(res.blocked_by_protection);
    }

    let satchel = resolve_loot_attempt_pure(EscrowSlotClass::RaidSatchelPending, 80, 120);
    assert_eq!(satchel.units_looted, 80);
    assert!(!satchel.blocked_by_protection);
}

#[test]
fn digest_resists_xor_shift_cancellation_and_failed_mask_precedence_is_preserved() {
    let base = sample_pod(true);
    let mut shifted = base;
    shifted[0].starter_cards_count = shifted[0].starter_cards_count.wrapping_add(0x100);
    shifted[0].banked_stash_units = shifted[0].banked_stash_units.wrapping_add(0x01);

    let d1 = compute_escrow_settlement_digest("raid-escrow-03", true, Some(2), &base);
    let d2 = compute_escrow_settlement_digest("raid-escrow-03", true, Some(2), &shifted);
    assert_ne!(d1, d2);

    // Seat 1 failed independently while seat 2 betrayed and extracted.
    let receipt = settle_pod_betrayal_escrow("raid-escrow-04", true, Some(2), 0b0010, base)
        .expect("settlement succeeds");
    assert_eq!(receipt.total_pending_banked, 90);
    assert_eq!(receipt.total_pending_forfeited_failed, 85);
    assert_eq!(receipt.total_pending_looted_by_betrayal, 80 + 95);
    assert_eq!(receipt.total_pending_lost_or_looted, 80 + 85 + 95);
    assert!(receipt.loot_conserved);
}
