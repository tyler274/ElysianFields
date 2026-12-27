#![forbid(unsafe_code)]
//! Integration tests for starter-deck non-losability, multi-party Ante escrow
//! conservation, and permanent intaglio/reverse-intaglio unlock ledgers.

use ef_lapidary_extraction::{
    AnteEscrowOutcome, CardProvenance, ExtractionRaidOutcome, INTAGLIO_ESCROW_KANI_HARNESS_COUNT,
    IntaglioEscrowError, IntaglioTier, IntaglioUnlockKind, RaiderIntaglioLedger,
    can_forfeit_deck_pure, lock_ante_escrow_pool, settle_ante_escrow_pool,
    validate_ante_stake_card, verify_permanence_mask,
};

#[test]
fn starter_deck_protection_blocks_staking_and_forfeits() {
    assert_eq!(INTAGLIO_ESCROW_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        validate_ante_stake_card(42, CardProvenance::SoulboundStarter, 2),
        Err(IntaglioEscrowError::StarterCardProtected { card_id: 42 })
    );
    assert_eq!(
        validate_ante_stake_card(7, CardProvenance::EarnedTradable, 0),
        Err(IntaglioEscrowError::StarterDeckFloorBreached { remaining_decks: 0 })
    );
    assert_eq!(
        validate_ante_stake_card(7, CardProvenance::EarnedTradable, 1),
        Ok(())
    );
    assert!(!can_forfeit_deck_pure(true, 3));
    assert!(!can_forfeit_deck_pure(false, 0));
    assert!(can_forfeit_deck_pure(false, 1));
}

#[test]
fn multi_party_ante_escrow_conserves_balances_on_winner_tie_and_abort() {
    let entries = [(0_u8, 500_u64, 100), (1, 400, 150), (2, 300, 50)];
    let mut win_pool = lock_ante_escrow_pool(&entries).expect("valid 3-seat pool");
    let win = settle_ante_escrow_pool(&mut win_pool, AnteEscrowOutcome::Winner(1))
        .expect("winner settles cleanly");
    assert!(win.conserved);
    assert_eq!(win.pre_total_balance, 1_200);
    assert_eq!(win.post_total_balance, 1_200);
    assert_eq!(win.final_balances[..3], [400, 550, 250]);
    assert_eq!(
        settle_ante_escrow_pool(&mut win_pool, AnteEscrowOutcome::TieRefund),
        Err(IntaglioEscrowError::EscrowAlreadySettled)
    );

    let mut tie_pool = lock_ante_escrow_pool(&entries).expect("valid tie pool");
    let tie = settle_ante_escrow_pool(&mut tie_pool, AnteEscrowOutcome::TieRefund)
        .expect("tie refunds cleanly");
    assert!(tie.conserved);
    assert_eq!(tie.final_balances[..3], [500, 400, 300]);

    let mut abort_pool = lock_ante_escrow_pool(&entries).expect("valid abort pool");
    let abort = settle_ante_escrow_pool(&mut abort_pool, AnteEscrowOutcome::AbortRefund)
        .expect("abort refunds cleanly");
    assert!(abort.conserved);
    assert_eq!(abort.final_balances[..3], [500, 400, 300]);

    assert_eq!(
        lock_ante_escrow_pool(&[(0, 100, 10)]),
        Err(IntaglioEscrowError::InvalidSeatCount { count: 1 })
    );
    assert_eq!(
        lock_ante_escrow_pool(&[(0, 100, 10), (0, 100, 10)]),
        Err(IntaglioEscrowError::DuplicateSeat { seat: 0 })
    );
    assert_eq!(
        lock_ante_escrow_pool(&[(0, 20, 50), (1, 100, 10)]),
        Err(IntaglioEscrowError::InsufficientBalance {
            seat: 0,
            available: 20,
            required: 50,
        })
    );
}

#[test]
fn intaglio_unlock_ledger_persists_across_failed_extractions_and_blocks_downgrades() {
    let mut ledger = RaiderIntaglioLedger::new(250);
    assert_eq!(
        ledger.learn_design(
            64,
            IntaglioUnlockKind::ReverseIntaglio,
            IntaglioTier::FrontSignetIntaglio
        ),
        Err(IntaglioEscrowError::DesignSlotOutOfRange { slot: 64 })
    );
    assert_eq!(
        ledger.learn_design(
            5,
            IntaglioUnlockKind::StandardIntaglio,
            IntaglioTier::FrontSignetIntaglio
        ),
        Ok(true)
    );
    assert_eq!(
        ledger.learn_design(
            12,
            IntaglioUnlockKind::ReverseIntaglio,
            IntaglioTier::ReverseCharacterIntaglio
        ),
        Ok(true)
    );
    // Attempting a lower tier never downgrades an unlocked slot.
    assert_eq!(
        ledger.learn_design(
            12,
            IntaglioUnlockKind::ReverseIntaglio,
            IntaglioTier::FrontSignetIntaglio
        ),
        Ok(false)
    );
    assert_eq!(
        ledger.records[&12].tier,
        IntaglioTier::ReverseCharacterIntaglio
    );

    // Failed extraction loses backpack materials only; designs and bank remain intact.
    let saved_mask = ledger.unlocked_design_mask;
    ledger.load_backpack(180);
    ledger
        .settle_extraction(ExtractionRaidOutcome::FailedExtraction)
        .expect("failed extraction settles cleanly");
    assert_eq!(ledger.unlocked_design_mask, saved_mask);
    assert_eq!(ledger.records.len(), 2);
    assert_eq!(ledger.banked_materials, 250);
    assert_eq!(ledger.backpack_materials, 0);
    assert_eq!(ledger.forfeited_backpack_materials, 180);

    // Safe extraction banks backpack materials while keeping unlocks intact.
    ledger.load_backpack(95);
    ledger
        .settle_extraction(ExtractionRaidOutcome::Extracted)
        .expect("safe extraction settles cleanly");
    assert_eq!(ledger.unlocked_design_mask, saved_mask);
    assert_eq!(ledger.banked_materials, 345);
    assert_eq!(ledger.backpack_materials, 0);
    assert_eq!(ledger.forfeited_backpack_materials, 180);

    assert_eq!(
        verify_permanence_mask(0b110, 0b100),
        Err(IntaglioEscrowError::DesignPermanenceViolation { lost_bits: 0b010 })
    );
}
