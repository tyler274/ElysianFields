//! Integration tests for lapidary ante negotiation consensus, NPC escrow
//! splits, starter/design permanence, and exact integer raid ledger conservation.

use ef_lapidary_extraction::{
    AssetProtectionClass, EscrowGuardError, MAX_NPC_BROKER_FEE_BPS, RaidMaterialLedger,
    SettlementOperation, WagerConsentRecord, assert_operation_allowed_on_assets,
    assert_starter_and_design_permanence, compute_npc_escrow_split, is_asset_operation_permitted,
    validate_ante_negotiation_consensus,
};

#[test]
fn ante_consensus_requires_enabled_unique_opted_in_matching_terms_and_signatures() {
    let terms = 0xCAFE_BABE_1234_5678;
    let sigs = [0x1111_u64, 0x2222, 0x3333, 0x4444];
    let seats = [
        WagerConsentRecord {
            seat_id: 0,
            opted_in: true,
            agreed_terms_hash: terms,
            signature_tag: sigs[0],
        },
        WagerConsentRecord {
            seat_id: 1,
            opted_in: true,
            agreed_terms_hash: terms,
            signature_tag: sigs[1],
        },
        WagerConsentRecord {
            seat_id: 2,
            opted_in: true,
            agreed_terms_hash: terms,
            signature_tag: sigs[2],
        },
        WagerConsentRecord {
            seat_id: 3,
            opted_in: true,
            agreed_terms_hash: terms,
            signature_tag: sigs[3],
        },
    ];

    assert_eq!(
        validate_ante_negotiation_consensus(true, terms, &seats, &sigs),
        Ok(())
    );
    assert_eq!(
        validate_ante_negotiation_consensus(false, terms, &seats, &sigs),
        Err(EscrowGuardError::AnteDisabled)
    );

    let mut declined = seats;
    declined[2].opted_in = false;
    assert_eq!(
        validate_ante_negotiation_consensus(true, terms, &declined, &sigs),
        Err(EscrowGuardError::NonUnanimousConsent { seat_id: 2 })
    );

    let mut bad_terms = seats;
    bad_terms[1].agreed_terms_hash = 999;
    assert_eq!(
        validate_ante_negotiation_consensus(true, terms, &bad_terms, &sigs),
        Err(EscrowGuardError::TermsHashMismatch { seat_id: 1 })
    );

    let mut bad_sig = seats;
    bad_sig[3].signature_tag = 0;
    assert_eq!(
        validate_ante_negotiation_consensus(true, terms, &bad_sig, &sigs),
        Err(EscrowGuardError::InvalidOrMissingSignature { seat_id: 3 })
    );

    let mut dup_seat = seats;
    dup_seat[1].seat_id = 0;
    assert_eq!(
        validate_ante_negotiation_consensus(true, terms, &dup_seat, &sigs),
        Err(EscrowGuardError::DuplicateSeat { seat_id: 0 })
    );
}

#[test]
fn npc_escrow_split_conserves_gross_pool_and_caps_fee() {
    let split = compute_npc_escrow_split(1_003, 500).expect("valid fee");
    assert_eq!(split.broker_fee + split.winner_payout, split.gross_pool);
    assert_eq!(
        compute_npc_escrow_split(1_000, MAX_NPC_BROKER_FEE_BPS + 1),
        Err(EscrowGuardError::BrokerFeeTooHigh {
            fee_bps: MAX_NPC_BROKER_FEE_BPS + 1
        })
    );
}

#[test]
fn starter_cards_and_learned_designs_are_unloseable_under_every_operation() {
    let ops = [
        SettlementOperation::AnteWager,
        SettlementOperation::ExtractionForfeit,
        SettlementOperation::PlayerTransfer,
        SettlementOperation::NpcFeeSeizure,
        SettlementOperation::RaidWipeLoss,
    ];
    for op in ops {
        assert!(!is_asset_operation_permitted(
            AssetProtectionClass::SoulboundStarterCard,
            op
        ));
        assert!(!is_asset_operation_permitted(
            AssetProtectionClass::PermanentLearnedDesign,
            op
        ));
        assert!(
            assert_operation_allowed_on_assets(&[AssetProtectionClass::SoulboundStarterCard], op)
                .is_err()
        );
        assert!(
            assert_operation_allowed_on_assets(&[AssetProtectionClass::PermanentLearnedDesign], op)
                .is_err()
        );
    }

    assert_eq!(
        assert_starter_and_design_permanence(1, 1, 0b1011, 0b1111),
        Ok(())
    );
    assert_eq!(
        assert_starter_and_design_permanence(2, 1, 0b1011, 0b1011),
        Err(EscrowGuardError::StarterFloorViolated {
            before: 2,
            after: 1
        })
    );
    assert_eq!(
        assert_starter_and_design_permanence(1, 1, 0b1011, 0b1001),
        Err(EscrowGuardError::LearnedDesignLost {
            before: 0b1011,
            after: 0b1001
        })
    );
}

#[test]
fn raid_material_ledger_strictly_conserves_across_gather_bank_and_forfeit() {
    let mut ledger = RaidMaterialLedger::new(500);
    assert!(ledger.is_conserved());

    ledger.record_gather(200).expect("gather");
    assert!(ledger.is_conserved());
    assert_eq!(ledger.pending, 200);

    ledger.bank_pending(120).expect("bank");
    assert!(ledger.is_conserved());
    assert_eq!(ledger.banked, 620);
    assert_eq!(ledger.pending, 80);

    ledger.forfeit_pending(80).expect("forfeit");
    assert!(ledger.is_conserved());
    assert_eq!(ledger.pending, 0);
    assert_eq!(ledger.forfeited, 80);

    assert_eq!(
        ledger.bank_pending(1),
        Err(EscrowGuardError::InsufficientPending {
            requested: 1,
            available: 0
        })
    );
    assert!(ledger.validate_conservation().is_ok());

    let mut tampered = ledger;
    tampered.banked += 1;
    assert!(!tampered.is_conserved());
    assert!(tampered.validate_conservation().is_err());
}
