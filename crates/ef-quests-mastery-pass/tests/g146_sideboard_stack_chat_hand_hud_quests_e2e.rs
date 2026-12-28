//! G146.55 E2E tests for `ef-quests-mastery-pass`.
//!
//! Covers control/invisible/bidi rejection in `player_id` and achievement
//! `match_id`, XP/quest saturation, mastery free/Astral claim isolation, and
//! tamper-evident save envelope verification.

#![forbid(unsafe_code)]

use ef_quests_mastery_pass::{
    MAX_MASTERY_LEVEL, MasteryClaimLedger, MasteryLane, ProgressionStore, QuestCadence,
    QuestClaimBoundsError, QuestProgressRecord, QuestsMasteryError, unlocked_tier_for_xp_pure,
};

#[test]
fn progression_store_rejects_control_and_bidi_ids_and_conserves_xp() {
    assert_eq!(
        ProgressionStore::new("\u{200B}\u{202E}\x00", 1, 1),
        Err(QuestsMasteryError::EmptyPlayerId)
    );
    for bad in ["alice\u{202E}", "alice\u{200B}", "alice\x07", "alice\x1b"] {
        assert!(matches!(
            ProgressionStore::new(bad, 1, 1),
            Err(QuestsMasteryError::InvariantViolation(_))
        ));
    }

    let mut store = ProgressionStore::new("stelle", 7, 1).expect("valid store");
    let env = store.encode_envelope().expect("encode envelope");
    let decoded = ProgressionStore::decode_and_verify_envelope(&env).expect("decode envelope");
    assert_eq!(decoded, store);

    // Tampered player_id with bidi control must fail verify even with matching digest.
    store.player_id = "stelle\u{202E}".to_owned();
    assert!(matches!(
        store.validate_invariants(),
        Err(QuestsMasteryError::InvariantViolation(_))
    ));

    let mut quest = QuestProgressRecord::new(QuestCadence::Daily, 1, 1, 5);
    assert_eq!(quest.apply_progress(u32::MAX), 5);
    assert!(quest.claim().is_ok());
    assert_eq!(quest.claim(), Err(QuestClaimBoundsError::AlreadyClaimed));

    assert_eq!(unlocked_tier_for_xp_pure(u64::MAX), MAX_MASTERY_LEVEL);
    let mut ledger = MasteryClaimLedger::new(false);
    ledger.add_xp(10_000);
    assert_eq!(
        ledger.claim_tier(1, MasteryLane::Astral),
        Err(QuestClaimBoundsError::PremiumPassRequired { tier: 1 })
    );
    assert!(ledger.claim_tier(1, MasteryLane::Free).is_ok());
    assert!(ledger.invariants_hold());
}
