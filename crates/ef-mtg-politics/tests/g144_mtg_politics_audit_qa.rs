#![forbid(unsafe_code)]

use ef_mtg_politics::{
    MAX_ENFORCEMENT_FEE_BPS, can_lock_escrow_quorum_pure, compute_enforcement_settlement_pure,
    is_item_wagerable_pure,
};

#[test]
fn starter_cards_and_learned_designs_are_never_wagerable() {
    assert!(is_item_wagerable_pure(false, false));
    assert!(!is_item_wagerable_pure(true, false));
    assert!(!is_item_wagerable_pure(false, true));
    assert!(!is_item_wagerable_pure(true, true));
}

#[test]
fn escrow_quorum_and_settlement_conserve_totals_and_cap_fees() {
    assert!(!can_lock_escrow_quorum_pure(0b0001, 0b1111));
    assert!(!can_lock_escrow_quorum_pure(0b1_0011, 0b1_1111));
    assert!(!can_lock_escrow_quorum_pure(0b0011, 0b0001));
    assert!(can_lock_escrow_quorum_pure(0b0011, 0b0011));
    assert!(can_lock_escrow_quorum_pure(0b1111, 0b1111));

    let (p2p_fee, p2p_payout) = compute_enforcement_settlement_pure(u64::MAX, 10_000, false);
    assert_eq!(p2p_fee, 0);
    assert_eq!(p2p_payout, u64::MAX);

    let (npc_fee, npc_payout) = compute_enforcement_settlement_pure(10_000, u16::MAX, true);
    assert_eq!(npc_fee, u64::from(MAX_ENFORCEMENT_FEE_BPS));
    assert_eq!(npc_fee + npc_payout, 10_000);

    let (max_fee, max_payout) = compute_enforcement_settlement_pure(u64::MAX, u16::MAX, true);
    assert_eq!(max_fee.checked_add(max_payout), Some(u64::MAX));
}
