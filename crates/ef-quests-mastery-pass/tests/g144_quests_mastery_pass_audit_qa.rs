#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-quests-mastery-pass` covering quest progress
//! saturation, claim idempotency, mastery free/Astral track isolation, XP cap
//! monotonicity, and tamper-evident save envelope rejection.

use ef_quests_mastery_pass::store::MAX_PROGRESSION_SAVE_BYTES;
use ef_quests_mastery_pass::{
    MAX_MASTERY_LEVEL, MasteryClaimLedger, MasteryLane, ProgressionStore, QuestCadence,
    QuestClaimBoundsError, QuestProgressRecord, QuestsMasteryError, unlocked_tier_for_xp_pure,
};

#[test]
fn quest_progress_saturates_and_mastery_claims_are_idempotent_and_isolated() {
    let mut q = QuestProgressRecord::new(QuestCadence::Daily, 42, 1, 10);
    assert_eq!(q.apply_progress(u32::MAX), 10);
    assert_eq!(q.progress, 10);
    assert!(q.is_milestone_unlocked());
    assert!(q.claim().is_ok());
    assert_eq!(q.claim(), Err(QuestClaimBoundsError::AlreadyClaimed));
    assert_eq!(q.apply_progress(5), 0);

    let mut zero_q = QuestProgressRecord::new(QuestCadence::Weekly, 99, 0, 0);
    assert_eq!(zero_q.claim(), Err(QuestClaimBoundsError::ZeroTarget));

    assert_eq!(unlocked_tier_for_xp_pure(u64::MAX), MAX_MASTERY_LEVEL);
    let mut ledger = MasteryClaimLedger::new(false);
    ledger.add_xp(5_000);
    assert_eq!(
        ledger.claim_tier(1, MasteryLane::Astral),
        Err(QuestClaimBoundsError::PremiumPassRequired { tier: 1 })
    );
    assert!(ledger.claim_tier(1, MasteryLane::Free).is_ok());
    assert_eq!(
        ledger.claim_tier(1, MasteryLane::Free),
        Err(QuestClaimBoundsError::TierAlreadyClaimed {
            tier: 1,
            lane: MasteryLane::Free,
        })
    );
    ledger.unlock_premium();
    assert!(ledger.claim_tier(1, MasteryLane::Astral).is_ok());
    assert!(ledger.invariants_hold());
}

#[test]
fn progression_store_envelope_rejects_tamper_and_oversized_payload() {
    let store = ProgressionStore::new("stelle", 7, 1).expect("store");
    let mut env = store.encode_envelope().expect("encode");
    env.digest ^= 1;
    assert!(matches!(
        ProgressionStore::decode_and_verify_envelope(&env),
        Err(QuestsMasteryError::DigestMismatch { .. })
    ));

    let oversized = " ".repeat(MAX_PROGRESSION_SAVE_BYTES + 1);
    assert!(matches!(
        ProgressionStore::from_json(&oversized),
        Err(QuestsMasteryError::Serialization(_))
    ));
}
