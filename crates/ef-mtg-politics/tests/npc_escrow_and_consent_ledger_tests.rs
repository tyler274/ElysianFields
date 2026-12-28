//! Integration tests for NPC/Env escrow deals, breach reputation, and Ante consent ledger.

use ef_mtg_politics::{
    ConsentLedgerError, DEFAULT_BREACH_PENALTY_BPS, DealEscrowMode, EscrowDealState,
    MAX_REPUTATION_BPS, NpcEscrowConsentLedger, StakeAssetClass, can_enter_escrow,
    can_lock_ante_wager,
};

#[test]
fn rejects_starter_decks_and_permanent_learned_designs_from_escrow() {
    let mut ledger = NpcEscrowConsentLedger::new();
    assert!(matches!(
        ledger.propose_deal(
            DealEscrowMode::NpcEnforced,
            StakeAssetClass::StarterDeckProtected,
            1,
            0b0011,
            "Illegal starter wager",
        ),
        Err(ConsentLedgerError::ProtectedAssetRejected {
            asset_class: StakeAssetClass::StarterDeckProtected
        })
    ));
    assert!(matches!(
        ledger.propose_deal(
            DealEscrowMode::EnvironmentEnforced,
            StakeAssetClass::LearnedGemDesignPermanent,
            1,
            0b1111,
            "Illegal design wager",
        ),
        Err(ConsentLedgerError::ProtectedAssetRejected {
            asset_class: StakeAssetClass::LearnedGemDesignPermanent
        })
    ));
}

#[test]
fn enforces_unanimous_consent_before_locking_ante_wager() {
    let mut ledger = NpcEscrowConsentLedger::new();
    let deal_id = ledger
        .propose_deal(
            DealEscrowMode::NpcEnforced,
            StakeAssetClass::ConsumableGemMaterial,
            1_000,
            0b0111, // seats 0, 1, 2
            "Non-aggression truce for 2 turns",
        )
        .expect("propose valid deal");

    // Seat 3 is not a party and cannot consent.
    assert!(matches!(
        ledger.record_consent(deal_id, 3),
        Err(ConsentLedgerError::SeatNotInParty {
            deal_id: _,
            seat: 3
        })
    ));

    // Partial consent (seats 0 and 1) must reject lock.
    assert!(!ledger.record_consent(deal_id, 0).expect("seat 0 consent"));
    assert!(!ledger.record_consent(deal_id, 1).expect("seat 1 consent"));
    assert!(matches!(
        ledger.lock_deal(deal_id),
        Err(ConsentLedgerError::MissingUnanimousConsent { .. })
    ));

    // Seat 2 completes unanimous consent; lock succeeds and assesses 5% NPC fee.
    assert!(ledger.record_consent(deal_id, 2).expect("seat 2 consent"));
    ledger.lock_deal(deal_id).expect("lock succeeds");
    assert_eq!(ledger.deal(deal_id).unwrap().state, EscrowDealState::Locked);
    assert_eq!(ledger.total_broker_fees_units(), 50);
}

#[test]
fn settles_honored_deals_and_penalizes_breaches_across_all_modes() {
    let mut ledger = NpcEscrowConsentLedger::new();
    let d1 = ledger
        .propose_deal(
            DealEscrowMode::DirectPlayer,
            StakeAssetClass::OptionalWagerCard,
            200,
            0b0011,
            "Direct truce",
        )
        .expect("d1");
    ledger.record_consent(d1, 0).unwrap();
    ledger.record_consent(d1, 1).unwrap();
    ledger.lock_deal(d1).unwrap();
    ledger.settle_honored(d1).unwrap();
    assert_eq!(ledger.reputation(0).unwrap().deals_honored, 1);
    assert_eq!(
        ledger.reputation(0).unwrap().reputation_bps,
        MAX_REPUTATION_BPS
    );

    let d2 = ledger
        .propose_deal(
            DealEscrowMode::EnvironmentEnforced,
            StakeAssetClass::ConsumableGemMaterial,
            400,
            0b1010, // seats 1 and 3
            "Environment escrow pact",
        )
        .expect("d2");
    ledger.record_consent(d2, 1).unwrap();
    ledger.record_consent(d2, 3).unwrap();
    ledger.lock_deal(d2).unwrap();

    let rep = ledger
        .record_breach(d2, 1, DEFAULT_BREACH_PENALTY_BPS)
        .expect("breach recorded");
    assert_eq!(rep.deals_breached, 1);
    // 1_500 + 500 environment penalty = 2_000 bps drop.
    assert_eq!(rep.reputation_bps, 8_000);
    assert_eq!(rep.escrow_surcharge_bps(), 400);
    assert_eq!(ledger.deal(d2).unwrap().state, EscrowDealState::Breached);

    // Deterministic digest check.
    let mut ledger_clone = ledger.clone();
    assert_eq!(ledger.ledger_digest_64(), ledger_clone.ledger_digest_64());
    let d3 = ledger_clone
        .propose_deal(
            DealEscrowMode::DirectPlayer,
            StakeAssetClass::ConsumableGemMaterial,
            10,
            0b0001,
            "Extra deal",
        )
        .unwrap();
    ledger_clone.cancel_deal(d3).unwrap();
    assert_ne!(ledger.ledger_digest_64(), ledger_clone.ledger_digest_64());
}

#[test]
fn exhaustive_consent_and_asset_protection_spot_check() {
    for party in 0u8..=15 {
        for consent in 0u8..=15 {
            for asset_tag in 0u8..4 {
                let asset = StakeAssetClass::from_u8_mod(asset_tag);
                let locked = can_lock_ante_wager(party, consent, asset);
                if party == 0 || (consent & party) != party {
                    assert!(!locked);
                }
                if !can_enter_escrow(asset) {
                    assert!(!locked);
                }
            }
        }
    }
}
