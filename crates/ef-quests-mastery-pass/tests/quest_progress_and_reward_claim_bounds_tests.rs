use ef_quests_mastery_pass::mastery::{
    MAX_MASTERY_LEVEL, MasteryLane, MasteryTrackState, XP_PER_LEVEL,
};
use ef_quests_mastery_pass::quest_progress_and_reward_claim_bounds::{
    MASTERY_VALID_TIER_MASK, MasteryClaimLedger, QUEST_MASTERY_BOUNDS_KANI_HARNESS_COUNT,
    QuestClaimBoundsError, QuestProgressRecord, clamp_quest_progress_pure,
    is_quest_milestone_unlocked_pure, tier_bit_pure, unlocked_tier_for_xp_pure,
};
use ef_quests_mastery_pass::quests::{QuestCadence, QuestState};

#[test]
fn quest_progress_clamps_overflow_and_enforces_exact_single_claim() {
    assert_eq!(clamp_quest_progress_pure(0, u32::MAX, 20), (20, 20));
    assert_eq!(clamp_quest_progress_pure(25, 10, 20), (20, 0));
    assert_eq!(clamp_quest_progress_pure(5, 10, 0), (0, 0));
    assert!(!is_quest_milestone_unlocked_pure(0, 0));
    assert!(!is_quest_milestone_unlocked_pure(19, 20));
    assert!(is_quest_milestone_unlocked_pure(20, 20));

    let mut rec = QuestProgressRecord::new(QuestCadence::Daily, 0xABCD, 3, 15);
    assert_eq!(rec.apply_progress(10), 10);
    assert!(!rec.is_milestone_unlocked());
    assert_eq!(
        rec.claim(),
        Err(QuestClaimBoundsError::Incomplete {
            progress: 10,
            target: 15,
        })
    );

    assert_eq!(rec.apply_progress(u32::MAX), 5);
    assert_eq!(rec.progress, 15);
    assert!(rec.can_claim());
    assert_eq!(rec.apply_progress(7), 0);

    let receipt = rec.claim().expect("first claim succeeds");
    assert_ne!(receipt, 0);
    assert_eq!(rec.claim(), Err(QuestClaimBoundsError::AlreadyClaimed));
    assert_eq!(rec.apply_progress(100), 0);

    let mut zero_target = QuestProgressRecord::new(QuestCadence::Weekly, 0x9999, 1, 0);
    assert_eq!(zero_target.claim(), Err(QuestClaimBoundsError::ZeroTarget));

    let mut state = QuestState::new(42, 0);
    let first_id = state.dailies[0].id.clone();
    let _ = state.add_quest_progress(&first_id, u32::MAX);
    let bridged = QuestProgressRecord::from_active_quest(&state.dailies[0]);
    assert_eq!(bridged.progress, bridged.target);
    assert!(bridged.can_claim());
}

#[test]
fn mastery_ledger_prevents_double_claim_and_isolates_free_and_astral_tracks() {
    assert_eq!(QUEST_MASTERY_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MASTERY_VALID_TIER_MASK, (1_u64 << 50) - 1);
    assert_eq!(
        tier_bit_pure(0),
        Err(QuestClaimBoundsError::InvalidTier {
            tier: 0,
            max_tier: MAX_MASTERY_LEVEL,
        })
    );
    assert_eq!(
        tier_bit_pure(MAX_MASTERY_LEVEL + 1),
        Err(QuestClaimBoundsError::InvalidTier {
            tier: MAX_MASTERY_LEVEL + 1,
            max_tier: MAX_MASTERY_LEVEL,
        })
    );
    assert_eq!(unlocked_tier_for_xp_pure(u64::MAX), MAX_MASTERY_LEVEL);

    let mut ledger = MasteryClaimLedger::new(false);
    assert!(ledger.invariants_hold());
    assert_eq!(ledger.unlocked_tier(), 1);
    assert_eq!(
        ledger.claim_tier(2, MasteryLane::Free),
        Err(QuestClaimBoundsError::TierLocked {
            requested: 2,
            unlocked: 1,
        })
    );
    assert_eq!(
        ledger.claim_tier(1, MasteryLane::Astral),
        Err(QuestClaimBoundsError::PremiumPassRequired { tier: 1 })
    );

    let _free_r1 = ledger
        .claim_tier(1, MasteryLane::Free)
        .expect("free tier 1 claim succeeds");
    assert_eq!(ledger.claimed_count(MasteryLane::Free), 1);
    assert_eq!(ledger.claimed_count(MasteryLane::Astral), 0);
    assert_eq!(
        ledger.claim_tier(1, MasteryLane::Free),
        Err(QuestClaimBoundsError::TierAlreadyClaimed {
            tier: 1,
            lane: MasteryLane::Free,
        })
    );

    ledger.unlock_premium();
    let _astral_r1 = ledger
        .claim_tier(1, MasteryLane::Astral)
        .expect("astral tier 1 isolated from free claim");
    assert_eq!(ledger.claimed_count(MasteryLane::Free), 1);
    assert_eq!(ledger.claimed_count(MasteryLane::Astral), 1);
    assert!(ledger.invariants_hold());
    assert_eq!(
        ledger.claim_tier(1, MasteryLane::Astral),
        Err(QuestClaimBoundsError::TierAlreadyClaimed {
            tier: 1,
            lane: MasteryLane::Astral,
        })
    );

    let _ = ledger.add_xp(XP_PER_LEVEL * 100);
    assert_eq!(ledger.unlocked_tier(), MAX_MASTERY_LEVEL);
    assert!(
        ledger
            .claim_tier(MAX_MASTERY_LEVEL, MasteryLane::Astral)
            .is_ok()
    );
    assert!(ledger.invariants_hold());

    let mut track = MasteryTrackState::new();
    let _ = track.add_xp(XP_PER_LEVEL * 2);
    let _ = track.claim_reward(1, MasteryLane::Free);
    let bridged = MasteryClaimLedger::from_mastery_track_state(&track);
    assert_eq!(bridged.unlocked_tier(), 3);
    assert!(bridged.is_claimed(1, MasteryLane::Free));
    assert!(!bridged.is_claimed(1, MasteryLane::Astral));
    assert!(bridged.invariants_hold());
}
