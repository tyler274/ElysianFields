//! G148.41 E2E tests for `ef-mtg-politics`: deal/vote/consent/escrow safety
//! invariants, starter-deck and learned-design immunity, and reputation bounds.

#![forbid(unsafe_code)]

use ef_mtg_politics::{
    DEFAULT_BREACH_PENALTY_BPS, DealTerms, MAX_REPUTATION_BPS, MIN_REPUTATION_BPS,
    NpcEscrowConsentLedger, PoliticsBoard, StakeAssetClass, can_enter_escrow, can_lock_ante_wager,
    clamp_bps, compute_enforcement_settlement_pure, has_unanimous_consent,
};
use ef_mtg_rules::PlayerId;

#[test]
fn politics_consent_escrow_immunity_and_reputation_bounds_hold() {
    assert!(can_enter_escrow(StakeAssetClass::ConsumableGemMaterial));
    assert!(can_enter_escrow(StakeAssetClass::OptionalWagerCard));
    assert!(!can_enter_escrow(StakeAssetClass::StarterDeckProtected));
    assert!(!can_enter_escrow(
        StakeAssetClass::LearnedGemDesignPermanent
    ));

    let all_four = 0b1111_u8;
    assert!(!has_unanimous_consent(0, 0));
    assert!(!has_unanimous_consent(all_four, 0b1110));
    assert!(has_unanimous_consent(all_four, all_four));
    assert!(can_lock_ante_wager(
        all_four,
        all_four,
        StakeAssetClass::OptionalWagerCard
    ));
    assert!(!can_lock_ante_wager(
        all_four,
        0b0111,
        StakeAssetClass::OptionalWagerCard
    ));
    assert!(!can_lock_ante_wager(
        all_four,
        all_four,
        StakeAssetClass::StarterDeckProtected
    ));

    let (fee, payout) = compute_enforcement_settlement_pure(100, 500, true);
    assert_eq!(fee + payout, 100);
    let (human_fee, human_payout) = compute_enforcement_settlement_pure(100, 500, false);
    assert_eq!((human_fee, human_payout), (0, 100));
    assert_eq!(clamp_bps(u16::MAX), 10_000);
    const { assert!(MIN_REPUTATION_BPS < MAX_REPUTATION_BPS) };
    const { assert!(DEFAULT_BREACH_PENALTY_BPS > 0) };

    let ledger = NpcEscrowConsentLedger::default();
    let d1 = ledger.ledger_digest_64();
    let d2 = ledger.ledger_digest_64();
    assert_eq!(d1, d2);

    let mut board = PoliticsBoard::new();
    let id = board
        .propose_deal(
            PlayerId(0),
            PlayerId(1),
            DealTerms::NoAttackUntilTurn { until_turn: 3 },
            2,
        )
        .expect("deal proposal");
    assert!(board.accept_deal(id, PlayerId(2)).is_err());
    assert!(board.accept_deal(id, PlayerId(1)).is_ok());
}
