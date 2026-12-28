#![forbid(unsafe_code)]
//! G143.58 QA suite for `ef-lapidary-extraction`: learned-design retention on wipe
//! and forging, starter-deck floor immunity, Ante escrow conservation, NPC broker
//! fee splits, and `RaidMaterialLedger` accounting bounds.

use ef_lapidary_extraction::{
    AnteEscrowOutcome, AssetProtectionClass, CardProvenance, EscrowGuardError,
    ExtractionRaidOutcome, IntaglioEscrowError, IntaglioTier, IntaglioUnlockKind, LearnedDesignId,
    LearnedDesignRecord, MAX_ESCROW_SEATS, MAX_INTAGLIO_DESIGN_SLOTS, MAX_NPC_BROKER_FEE_BPS,
    MaterialTier, MineralGrade, MineralSpecies, OpticalMetricsBps, PlayerVault, RaidLossReason,
    RaidMaterialLedger, RaiderIntaglioLedger, RoughMineralLot, SettlementOperation, TransferAction,
    WagerConsentRecord, assert_operation_allowed_on_assets, assert_starter_and_design_permanence,
    can_forfeit_deck_pure, compute_npc_escrow_split, forge_card_at_bench, is_card_stakeable_pure,
    lock_ante_escrow_pool, settle_ante_escrow_pool, validate_ante_negotiation_consensus,
    validate_ante_stake_card, verify_permanence_mask,
};

#[test]
fn forge_and_wipe_preserve_learned_designs_and_soulbound_starter_floor() {
    let mut vault = PlayerVault::new_with_starter_deck("stelle", 1, "Starter", Vec::new());
    assert!(vault.validate_invariants());
    assert_eq!(vault.legal_starter_deck_count(), 1);
    let anchor_id = vault.starter_decks()[0].card_instance_ids[0];
    assert!(
        vault
            .can_transfer_card(anchor_id, TransferAction::AnteWager)
            .is_err()
    );
    assert!(
        vault
            .remove_transferable_card(anchor_id, TransferAction::Trade)
            .is_err()
    );

    let design_id = LearnedDesignId(42);
    assert!(vault.learn_design(LearnedDesignRecord::new(
        design_id,
        "Astral Brilliant",
        16,
        MaterialTier::Relic,
        10,
    )));
    // Learning same design twice is idempotent.
    assert!(!vault.learn_design(LearnedDesignRecord::new(
        design_id,
        "Astral Brilliant",
        16,
        MaterialTier::Relic,
        10,
    )));

    // Loot two minerals; protect one in safe pocket, leave one exposed.
    vault.satchel.loot_to_satchel(RoughMineralLot::new(
        1,
        MineralSpecies::Diamond,
        MineralGrade::Imperial,
        250,
        "ruins",
    ));
    vault.satchel.loot_to_satchel(RoughMineralLot::new(
        2,
        MineralSpecies::Quartz,
        MineralGrade::Standard,
        100,
        "ruins",
    ));
    vault
        .satchel
        .move_satchel_to_safe_pocket(1)
        .expect("protect lot 1");

    let wipe = vault.handle_raid_wipe(RaidLossReason::RaccoonBetrayal);
    assert_eq!(wipe.dropped_minerals.len(), 1);
    assert_eq!(wipe.dropped_minerals[0].id, 2);
    assert_eq!(wipe.preserved_safe_pocket_count, 1);
    assert_eq!(wipe.preserved_design_count, 1);
    assert_eq!(wipe.legal_starter_deck_count, 1);
    assert!(vault.grimoire().contains(design_id));

    // Extract lot 1 to secured stash and forge a variant; design MUST stay learned.
    let extracted = vault.satchel.extract();
    assert_eq!(extracted.len(), 1);
    let optics = OpticalMetricsBps {
        iso_bps: 8_500,
        cos_bps: 8_200,
        fire_bps: 7_200,
        scintillation_bps: 8_000,
        windowing_penalty_bps: 200,
    };
    let forged = vault
        .forge_from_secured_mineral("astral_sentinel", 500, design_id, 1, optics)
        .expect("forge variant");
    assert_eq!(forged.instance_id, 500);
    assert!(vault.grimoire().contains(design_id));
    assert!(vault.validate_invariants());

    // Unknown design fails closed cleanly via forge_card_at_bench.
    let grimoire_copy = vault.grimoire().clone();
    assert!(
        forge_card_at_bench(
            &grimoire_copy,
            &mut vault.satchel,
            "x",
            501,
            LearnedDesignId(999),
            1,
            optics,
        )
        .is_err()
    );
}

#[test]
fn escrow_pool_conservation_consensus_and_npc_fee_bounds_fail_closed() {
    assert!(!is_card_stakeable_pure(CardProvenance::SoulboundStarter));
    assert!(!can_forfeit_deck_pure(true, 3));
    assert!(!can_forfeit_deck_pure(false, 0));
    assert!(can_forfeit_deck_pure(false, 1));
    assert_eq!(
        validate_ante_stake_card(7, CardProvenance::SoulboundStarter, 1),
        Err(IntaglioEscrowError::StarterCardProtected { card_id: 7 })
    );
    assert_eq!(
        validate_ante_stake_card(8, CardProvenance::ForgedVariant, 0),
        Err(IntaglioEscrowError::StarterDeckFloorBreached { remaining_decks: 0 })
    );

    // Multi-party escrow rejects invalid seat counts, duplicates, and insufficient stakes.
    assert!(matches!(
        lock_ante_escrow_pool(&[(0, 100, 10)]),
        Err(IntaglioEscrowError::InvalidSeatCount { count: 1 })
    ));
    assert!(matches!(
        lock_ante_escrow_pool(&[
            (0, 100, 10),
            (1, 100, 10),
            (2, 100, 10),
            (3, 100, 10),
            (4, 100, 10)
        ]),
        Err(IntaglioEscrowError::InvalidSeatCount { count: 5 })
    ));
    assert!(matches!(
        lock_ante_escrow_pool(&[(0, 100, 10), (0, 100, 10)]),
        Err(IntaglioEscrowError::DuplicateSeat { seat: 0 })
    ));
    assert!(matches!(
        lock_ante_escrow_pool(&[(0, 5, 10), (1, 100, 10)]),
        Err(IntaglioEscrowError::InsufficientBalance {
            seat: 0,
            available: 5,
            required: 10
        })
    ));

    let mut pool = lock_ante_escrow_pool(&[(0, 100, 25), (1, 80, 35), (2, 50, 20), (3, 60, 40)])
        .expect("lock 4p escrow");
    assert_eq!(pool.seat_count, MAX_ESCROW_SEATS);
    let summary =
        settle_ante_escrow_pool(&mut pool, AnteEscrowOutcome::Winner(2)).expect("settle winner 2");
    assert!(summary.conserved);
    assert_eq!(summary.final_balances[2], 30 + 120);
    assert_eq!(
        settle_ante_escrow_pool(&mut pool, AnteEscrowOutcome::TieRefund),
        Err(IntaglioEscrowError::EscrowAlreadySettled)
    );

    // NPC broker fee split conserves gross_pool and rejects > 10% fee.
    assert_eq!(
        compute_npc_escrow_split(1_000, MAX_NPC_BROKER_FEE_BPS + 1),
        Err(EscrowGuardError::BrokerFeeTooHigh {
            fee_bps: MAX_NPC_BROKER_FEE_BPS + 1
        })
    );
    let split = compute_npc_escrow_split(1_000_003, 750).expect("valid split");
    assert_eq!(split.winner_payout + split.broker_fee, split.gross_pool);

    // Consensus & protected asset checks.
    let consents = [
        WagerConsentRecord {
            seat_id: 0,
            opted_in: true,
            agreed_terms_hash: 0xAA,
            signature_tag: 0x11,
        },
        WagerConsentRecord {
            seat_id: 1,
            opted_in: true,
            agreed_terms_hash: 0xAA,
            signature_tag: 0x22,
        },
    ];
    assert!(validate_ante_negotiation_consensus(true, 0xAA, &consents, &[0x11, 0x22]).is_ok());
    assert_eq!(
        validate_ante_negotiation_consensus(false, 0xAA, &consents, &[0x11, 0x22]),
        Err(EscrowGuardError::AnteDisabled)
    );
    assert!(matches!(
        assert_operation_allowed_on_assets(
            &[AssetProtectionClass::PermanentLearnedDesign],
            SettlementOperation::AnteWager
        ),
        Err(EscrowGuardError::ProtectedAssetViolation { .. })
    ));
}

#[test]
fn intaglio_unlock_ledger_and_raid_material_ledger_preserve_invariants() {
    let mut ledger = RaiderIntaglioLedger::new(200);
    assert_eq!(
        ledger.learn_design(
            MAX_INTAGLIO_DESIGN_SLOTS as u8,
            IntaglioUnlockKind::StandardIntaglio,
            IntaglioTier::FrontSignetIntaglio,
        ),
        Err(IntaglioEscrowError::DesignSlotOutOfRange { slot: 64 })
    );
    assert!(
        ledger
            .learn_design(
                3,
                IntaglioUnlockKind::ReverseIntaglio,
                IntaglioTier::FrontSignetIntaglio
            )
            .expect("learn slot 3")
    );
    assert!(
        !ledger
            .learn_design(
                3,
                IntaglioUnlockKind::StandardIntaglio,
                IntaglioTier::FrontSignetIntaglio
            )
            .expect("same tier no-op")
    );
    assert_eq!(ledger.load_backpack(75), 75);
    assert_eq!(
        ledger.settle_extraction(ExtractionRaidOutcome::Betrayed),
        Ok(75)
    );
    assert_eq!(ledger.unlocked_design_mask, 1_u64 << 3);
    assert_eq!(ledger.banked_materials, 200);
    assert_eq!(ledger.backpack_materials, 0);
    assert_eq!(ledger.forfeited_backpack_materials, 75);
    assert!(verify_permanence_mask(0b1010, 0b1011).is_ok());
    assert!(matches!(
        verify_permanence_mask(0b1010, 0b1000),
        Err(IntaglioEscrowError::DesignPermanenceViolation { lost_bits: 0b0010 })
    ));
    assert!(assert_starter_and_design_permanence(1, 1, 0b101, 0b111).is_ok());
    assert_eq!(
        assert_starter_and_design_permanence(2, 1, 0b101, 0b101),
        Err(EscrowGuardError::StarterFloorViolated {
            before: 2,
            after: 1
        })
    );
    assert_eq!(
        assert_starter_and_design_permanence(1, 1, 0b101, 0b001),
        Err(EscrowGuardError::LearnedDesignLost {
            before: 0b101,
            after: 0b001
        })
    );

    let mut mat = RaidMaterialLedger::new(500);
    mat.record_gather(120).expect("gather");
    mat.bank_pending(80).expect("bank");
    mat.forfeit_pending(40).expect("forfeit");
    assert!(mat.validate_conservation().is_ok());
    assert_eq!(
        mat.bank_pending(1),
        Err(EscrowGuardError::InsufficientPending {
            requested: 1,
            available: 0
        })
    );
    assert_eq!(
        mat.record_gather(u64::MAX),
        Err(EscrowGuardError::ArithmeticOverflow)
    );
    assert!(mat.is_conserved());
}
