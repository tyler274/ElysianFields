//! G147.17 E2E tests for `ef-mtg-politics`: strict Starter-Deck and learned
//! GemCAD design immunity from Ante wagering, unanimous consent quorum, and
//! exact settlement conservation.

#![forbid(unsafe_code)]

use ef_mtg_politics::{
    CardAsset, MAX_ENFORCEMENT_FEE_BPS, MultiplayerWagerError, MultiplayerWagerLedger,
    StarterDeckProtection, WagerEnforcementKind, WagerStakeItem, can_lock_escrow_quorum_pure,
    compute_enforcement_settlement_pure, is_item_wagerable_pure,
};
use ef_mtg_rules::PlayerId;

#[test]
fn starter_decks_and_learned_designs_are_strictly_immune_from_ante() {
    assert!(!is_item_wagerable_pure(true, false));
    assert!(!is_item_wagerable_pure(false, true));
    assert!(!is_item_wagerable_pure(true, true));
    assert!(is_item_wagerable_pure(false, false));

    let mut ledger = MultiplayerWagerLedger::new();
    let starter_item = WagerStakeItem {
        item_id: 101,
        owner_seat: 0,
        is_starter_card: true,
        is_learned_design: false,
        quantity: 1,
    };
    let design_item = WagerStakeItem {
        item_id: 202,
        owner_seat: 1,
        is_starter_card: false,
        is_learned_design: true,
        quantity: 1,
    };

    assert!(matches!(
        ledger.lock_escrow(
            1,
            WagerEnforcementKind::PlayerNegotiated,
            0b0011,
            0b0011,
            &[starter_item]
        ),
        Err(MultiplayerWagerError::StarterCardImmune { item_id: 101 })
    ));
    assert!(matches!(
        ledger.lock_escrow(
            2,
            WagerEnforcementKind::NpcEnforced,
            0b0011,
            0b0011,
            &[design_item]
        ),
        Err(MultiplayerWagerError::LearnedDesignImmune { item_id: 202 })
    ));

    // Sticky starter-deck protection ledger blocks loss across registered starter cards.
    let mut protection = StarterDeckProtection::new();
    let owner = PlayerId(0);
    protection
        .register_starter_deck(owner, "starter-astral", [1001, 1002])
        .expect("register starter deck");
    let protected_card = CardAsset::new(1001, "Sol Ring", true, Some("starter-astral".to_owned()));
    assert!(protection.has_legal_starter_deck(owner));
    assert!(protection.is_card_protected(protected_card.instance_id));
}

#[test]
fn escrow_requires_unanimous_consent_and_conserves_settlement_totals() {
    assert!(!can_lock_escrow_quorum_pure(0b0011, 0b0001));
    assert!(!can_lock_escrow_quorum_pure(0b0001, 0b0001));
    assert!(can_lock_escrow_quorum_pure(0b1111, 0b1111));

    let items = [
        WagerStakeItem {
            item_id: 1,
            owner_seat: 0,
            is_starter_card: false,
            is_learned_design: false,
            quantity: 500,
        },
        WagerStakeItem {
            item_id: 2,
            owner_seat: 1,
            is_starter_card: false,
            is_learned_design: false,
            quantity: 500,
        },
    ];

    let mut ledger = MultiplayerWagerLedger::new();
    assert!(matches!(
        ledger.lock_escrow(
            10,
            WagerEnforcementKind::PlayerNegotiated,
            0b0011,
            0b0001,
            &items
        ),
        Err(MultiplayerWagerError::MissingUnanimousConsent)
    ));

    ledger
        .lock_escrow(
            10,
            WagerEnforcementKind::PlayerNegotiated,
            0b0011,
            0b0011,
            &items,
        )
        .expect("lock negotiated");
    let (fee_p, payout_p) = ledger.settle_escrow(10, 0, 500).expect("settle negotiated");
    assert_eq!((fee_p, payout_p), (0, 1_000));

    ledger
        .lock_escrow(
            11,
            WagerEnforcementKind::NpcEnforced,
            0b0011,
            0b0011,
            &items,
        )
        .expect("lock npc");
    let (fee_n, payout_n) = ledger.settle_escrow(11, 1, u16::MAX).expect("settle npc");
    assert_eq!(fee_n, 100);
    assert_eq!(payout_n, 900);
    assert_eq!(
        compute_enforcement_settlement_pure(1_000, MAX_ENFORCEMENT_FEE_BPS + 500, true),
        (100, 900)
    );
}
