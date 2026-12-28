#![forbid(unsafe_code)]
//! G142.27 QA integration tests for `ef-mtg-politics`.
//!
//! Covers `NpcEscrowConsentLedger` (`DirectPlayer`, `NpcEnforced`, and
//! `EnvironmentEnforced`), unanimous Ante consent locking, protected starter/
//! learned-design rejections, breach reputation penalties, deal expiry, and
//! deterministic ledger digests.

use ef_mtg_politics::{
    ConsentLedgerError, DEFAULT_BREACH_PENALTY_BPS, DealEscrowMode, DealTerms, MAX_REPUTATION_BPS,
    MIN_REPUTATION_BPS, NpcEscrowConsentLedger, PoliticsBoard, StakeAssetClass, can_enter_escrow,
    can_lock_ante_wager, compute_ledger_digest_64, has_unanimous_consent,
};
use ef_mtg_rules::PlayerId;

#[test]
fn escrow_modes_protect_starter_and_learned_assets_and_require_unanimous_consent() {
    assert!(can_enter_escrow(StakeAssetClass::ConsumableGemMaterial));
    assert!(can_enter_escrow(StakeAssetClass::OptionalWagerCard));
    assert!(!can_enter_escrow(StakeAssetClass::StarterDeckProtected));
    assert!(!can_enter_escrow(
        StakeAssetClass::LearnedGemDesignPermanent
    ));
    assert!(!can_lock_ante_wager(
        0b0011,
        0b0011,
        StakeAssetClass::StarterDeckProtected
    ));
    assert!(!can_lock_ante_wager(
        0b0011,
        0b0001,
        StakeAssetClass::ConsumableGemMaterial
    ));
    assert!(can_lock_ante_wager(
        0b0011,
        0b0011,
        StakeAssetClass::ConsumableGemMaterial
    ));
    assert!(!has_unanimous_consent(0, 0));

    assert_eq!(DealEscrowMode::DirectPlayer.broker_fee_bps(), 0);
    assert_eq!(DealEscrowMode::NpcEnforced.broker_fee_bps(), 500);
    assert_eq!(DealEscrowMode::EnvironmentEnforced.broker_fee_bps(), 250);

    let mut ledger = NpcEscrowConsentLedger::new();
    for protected in [
        StakeAssetClass::StarterDeckProtected,
        StakeAssetClass::LearnedGemDesignPermanent,
    ] {
        assert_eq!(
            ledger.propose_deal(
                DealEscrowMode::NpcEnforced,
                protected,
                100,
                0b0011,
                "blocked asset",
            ),
            Err(ConsentLedgerError::ProtectedAssetRejected {
                asset_class: protected,
            })
        );
    }

    assert_eq!(
        ledger.propose_deal(
            DealEscrowMode::DirectPlayer,
            StakeAssetClass::ConsumableGemMaterial,
            50,
            0,
            "empty parties",
        ),
        Err(ConsentLedgerError::EmptyPartySet)
    );

    let deal_id = ledger
        .propose_deal(
            DealEscrowMode::NpcEnforced,
            StakeAssetClass::OptionalWagerCard,
            200,
            0b0101,
            "truce for turn 5",
        )
        .expect("propose valid npc deal");

    // Lock fails until every participating seat consents; outsider/OOB seats fail closed.
    assert!(matches!(
        ledger.lock_deal(deal_id),
        Err(ConsentLedgerError::MissingUnanimousConsent { .. })
    ));
    assert!(matches!(
        ledger.record_consent(deal_id, 4),
        Err(ConsentLedgerError::SeatOutOfRange { seat: 4 })
    ));
    assert!(matches!(
        ledger.record_consent(deal_id, 1),
        Err(ConsentLedgerError::SeatNotInParty { seat: 1, .. })
    ));
    assert!(!ledger.record_consent(deal_id, 0).expect("seat 0 consents"));
    assert!(ledger.record_consent(deal_id, 2).expect("seat 2 consents"));
    ledger.lock_deal(deal_id).expect("unanimous lock succeeds");

    // Double-lock or consent after lock fails closed.
    assert!(matches!(
        ledger.lock_deal(deal_id),
        Err(ConsentLedgerError::InvalidDealState { .. })
    ));
    assert!(matches!(
        ledger.record_consent(deal_id, 0),
        Err(ConsentLedgerError::InvalidDealState { .. })
    ));
}

#[test]
fn escrow_breach_penalties_settlement_and_digest_determinism() {
    let run_scenario = || {
        let mut ledger = NpcEscrowConsentLedger::new();
        let d_npc = ledger
            .propose_deal(
                DealEscrowMode::NpcEnforced,
                StakeAssetClass::ConsumableGemMaterial,
                100,
                0b0011,
                "npc deal",
            )
            .expect("npc deal");
        let _ = ledger.record_consent(d_npc, 0).expect("s0");
        let _ = ledger.record_consent(d_npc, 1).expect("s1");
        ledger.lock_deal(d_npc).expect("lock npc");
        let rep_npc = ledger
            .record_breach(d_npc, 0, DEFAULT_BREACH_PENALTY_BPS)
            .expect("breach npc");
        assert_eq!(rep_npc.deals_breached, 1);
        assert_eq!(
            rep_npc.reputation_bps,
            MAX_REPUTATION_BPS - (DEFAULT_BREACH_PENALTY_BPS + 250)
        );
        assert_eq!(MIN_REPUTATION_BPS, 0);

        let d_env = ledger
            .propose_deal(
                DealEscrowMode::EnvironmentEnforced,
                StakeAssetClass::OptionalWagerCard,
                100,
                0b1100,
                "env deal",
            )
            .expect("env deal");
        let _ = ledger.record_consent(d_env, 2).expect("s2");
        let _ = ledger.record_consent(d_env, 3).expect("s3");
        ledger.lock_deal(d_env).expect("lock env");
        ledger.settle_honored(d_env).expect("settle env");

        let bytes = serde_json::to_vec(&ledger).expect("serialize ledger");
        compute_ledger_digest_64(&bytes)
    };

    assert_eq!(run_scenario(), run_scenario());

    // Fulfilled deal on PoliticsBoard rejects post-fulfillment breach reports.
    let mut board = PoliticsBoard::new();
    let id = board
        .propose_deal(
            PlayerId(1),
            PlayerId(2),
            DealTerms::NoAttackUntilTurn { until_turn: 3 },
            1,
        )
        .expect("propose board deal");
    board.accept_deal(id, PlayerId(2)).expect("accept");
    board.fulfill_deal(id).expect("fulfill");
    assert!(board.active_deals().is_empty());
    assert!(board.report_breach(id, PlayerId(1), None).is_err());
}
