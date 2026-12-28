#![forbid(unsafe_code)]

//! G146 end-to-end verification tests for `ef-mtg-politics`:
//! deal/wager escrow fee+payout conservation, unanimous consent gating,
//! starter-deck and learned-design immunity, and consent ledger checks.

use ef_mtg_politics::{
    MAX_ENFORCEMENT_FEE_BPS, can_lock_escrow_quorum_pure, compute_enforcement_settlement_pure,
    has_unanimous_consent, is_item_wagerable_pure,
};

#[test]
fn escrow_settlement_conserves_total_and_caps_broker_fees() {
    // Player-negotiated wagers carry zero broker fee.
    assert_eq!(
        compute_enforcement_settlement_pure(10_000, 500, false),
        (0, 10_000)
    );
    assert_eq!(
        compute_enforcement_settlement_pure(u64::MAX, u16::MAX, false),
        (0, u64::MAX)
    );

    // NPC/Environmental fees cap at MAX_ENFORCEMENT_FEE_BPS and conserve total exactly.
    for total in [0_u64, 1, 999, 10_000, 1_234_567, u64::MAX] {
        for fee_bps in [0_u16, 250, MAX_ENFORCEMENT_FEE_BPS, u16::MAX] {
            let (fee, payout) = compute_enforcement_settlement_pure(total, fee_bps, true);
            assert_eq!(fee.checked_add(payout), Some(total));
            let max_fee = ((total as u128) * (MAX_ENFORCEMENT_FEE_BPS as u128) / 10_000) as u64;
            assert!(fee <= max_fee);
        }
    }
}

#[test]
fn starter_decks_learned_designs_and_consent_quorum_fail_closed() {
    // Starter cards and permanent learned designs can NEVER be wagered.
    assert!(is_item_wagerable_pure(false, false));
    assert!(!is_item_wagerable_pure(true, false));
    assert!(!is_item_wagerable_pure(false, true));
    assert!(!is_item_wagerable_pure(true, true));

    // Escrow quorum requires >= 2 valid seats and full consent of all participants.
    assert!(!can_lock_escrow_quorum_pure(0b0001, 0b0001));
    assert!(!can_lock_escrow_quorum_pure(0b0011, 0b0001));
    assert!(!can_lock_escrow_quorum_pure(0b1_0011, 0b1_0011));
    assert!(can_lock_escrow_quorum_pure(0b0011, 0b0011));
    assert!(can_lock_escrow_quorum_pure(0b1111, 0b1111));

    // Unanimous consent requires all participating seats true.
    assert!(!has_unanimous_consent(0b1111, 0b0111));
    assert!(has_unanimous_consent(0b1111, 0b1111));
}
