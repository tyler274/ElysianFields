//! E2E audit tests for `ef-lapidary-extraction`: extraction loss vs. permanent
//! learned designs, Ante escrow conservation, and unconditional starter-deck immunity.

#![forbid(unsafe_code)]

use ef_lapidary_extraction::{
    AnteEscrowOutcome, CardProvenance, ExtractionRaidOutcome, IntaglioEscrowError, IntaglioTier,
    IntaglioUnlockKind, RaiderIntaglioLedger, can_forfeit_deck_pure, is_card_stakeable_pure,
    lock_ante_escrow_pool, settle_ante_escrow_pool, validate_ante_stake_card,
};

#[test]
fn starter_deck_ante_immunity_holds_even_when_escrow_is_active() {
    assert!(!is_card_stakeable_pure(CardProvenance::SoulboundStarter));
    assert!(is_card_stakeable_pure(CardProvenance::EarnedTradable));
    assert!(!can_forfeit_deck_pure(true, 3));
    assert!(!can_forfeit_deck_pure(false, 0));
    assert!(can_forfeit_deck_pure(false, 1));

    // Even when a player holds multiple starter decks, staking a soulbound starter card fails closed.
    assert_eq!(
        validate_ante_stake_card(42, CardProvenance::SoulboundStarter, 2),
        Err(IntaglioEscrowError::StarterCardProtected { card_id: 42 })
    );
    // Non-starter card cannot be staked if the starter-deck floor would be breached.
    assert_eq!(
        validate_ante_stake_card(99, CardProvenance::EarnedTradable, 0),
        Err(IntaglioEscrowError::StarterDeckFloorBreached { remaining_decks: 0 })
    );
    assert_eq!(
        validate_ante_stake_card(99, CardProvenance::EarnedTradable, 1),
        Ok(())
    );

    // Lock and settle a 2-seat unanimous Ante escrow pool conserving exact total balance.
    let mut pool = lock_ante_escrow_pool(&[(0, 100, 25), (1, 100, 25)]).expect("lock ok");
    assert_eq!(pool.total_pool, 50);

    let settled =
        settle_ante_escrow_pool(&mut pool, AnteEscrowOutcome::Winner(1)).expect("settle ok");
    assert!(settled.conserved);
    assert_eq!(settled.final_balances[0], 75);
    assert_eq!(settled.final_balances[1], 125);
    assert_eq!(settled.final_balances[0] + settled.final_balances[1], 200);

    let mut refund_pool = lock_ante_escrow_pool(&[(0, 100, 25), (1, 100, 25)]).expect("lock ok");
    let refunded = settle_ante_escrow_pool(&mut refund_pool, AnteEscrowOutcome::AbortRefund)
        .expect("refund ok");
    assert!(refunded.conserved);
    assert_eq!(refunded.final_balances[0], 100);
    assert_eq!(refunded.final_balances[1], 100);
}

#[test]
fn raider_ledger_forfeits_only_backpack_and_never_erases_designs() {
    let mut ledger = RaiderIntaglioLedger::new(250);
    assert!(
        ledger
            .learn_design(
                3,
                IntaglioUnlockKind::ReverseIntaglio,
                IntaglioTier::ReverseCharacterIntaglio,
            )
            .expect("learn ok")
    );
    let _ = ledger.load_backpack(80);
    let lost = ledger
        .settle_extraction(ExtractionRaidOutcome::Betrayed)
        .expect("betrayal settle ok");
    assert_eq!(lost, 80);
    assert_eq!(ledger.banked_materials, 250);
    assert_eq!(ledger.backpack_materials, 0);
    assert_eq!(ledger.forfeited_backpack_materials, 80);
    assert_ne!(ledger.unlocked_design_mask & (1_u64 << 3), 0);

    let _ = ledger.load_backpack(40);
    let gained = ledger
        .settle_extraction(ExtractionRaidOutcome::Extracted)
        .expect("extract ok");
    assert_eq!(gained, 40);
    assert_eq!(ledger.banked_materials, 290);
    assert_eq!(ledger.backpack_materials, 0);
    assert_ne!(ledger.unlocked_design_mask & (1_u64 << 3), 0);
}
