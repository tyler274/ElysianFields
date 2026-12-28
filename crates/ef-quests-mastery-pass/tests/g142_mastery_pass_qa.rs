#![forbid(unsafe_code)]

use ef_quests_mastery_pass::{
    MASTERY_VALID_TIER_MASK, MAX_INTAGLIO_MASTERY_LEVEL, MAX_MASTERY_LEVEL, MasteryClaimLedger,
    MasteryLane, ProgressionEvent, ProgressionStore, QuestCadence, QuestClaimBoundsError,
    QuestProgressRecord, QuestsMasteryError, XP_PER_LEVEL, apply_xp_monotonic,
    clamp_quest_progress_pure, competitive_power_bonus_bps, default_intaglio_mastery_track,
    mastery_level_for_xp, quest_claim_receipt_digest, reward_gates_starter_deck,
    showcase_quests_mastery_pass, showcase_quests_mastery_pass_json, tier_bit_pure,
    try_claim_mastery_mask_pure, try_claim_quest_pure, unlocked_tier_for_xp_pure,
};

#[test]
fn quest_progress_clamping_mastery_claim_ledger_and_receipt_digest_invariants() {
    assert_eq!(clamp_quest_progress_pure(0, 10, 0), (0, 0));
    assert_eq!(clamp_quest_progress_pure(5, u32::MAX, 10), (10, 5));
    assert_eq!(clamp_quest_progress_pure(10, 3, 10), (10, 0));

    let mut rec = QuestProgressRecord::new(QuestCadence::Daily, 0xCAFE, 7, 5);
    assert_eq!(rec.apply_progress(3), 3);
    assert_eq!(
        try_claim_quest_pure(rec),
        Err(QuestClaimBoundsError::Incomplete {
            progress: 3,
            target: 5,
        })
    );
    assert_eq!(rec.apply_progress(10), 2);
    let (claimed, receipt) = try_claim_quest_pure(rec).expect("completed quest claims once");
    assert!(claimed.claimed);
    assert_eq!(
        try_claim_quest_pure(claimed),
        Err(QuestClaimBoundsError::AlreadyClaimed)
    );
    assert_eq!(receipt, quest_claim_receipt_digest(&claimed));

    // Mastery pass bitmask covers exactly 1..=MAX_MASTERY_LEVEL (50).
    assert_eq!(
        MASTERY_VALID_TIER_MASK.count_ones(),
        u32::from(MAX_MASTERY_LEVEL)
    );
    assert!(tier_bit_pure(0).is_err());
    assert!(tier_bit_pure(MAX_MASTERY_LEVEL + 1).is_err());
    assert_eq!(unlocked_tier_for_xp_pure(0), 1);
    assert_eq!(unlocked_tier_for_xp_pure(u64::MAX), MAX_MASTERY_LEVEL);

    let mut ledger = MasteryClaimLedger::new(false);
    let unlocked = ledger.add_xp(XP_PER_LEVEL * 2);
    assert_eq!(unlocked, 3);
    assert_eq!(
        ledger.claim_tier(4, MasteryLane::Free),
        Err(QuestClaimBoundsError::TierLocked {
            requested: 4,
            unlocked: 3,
        })
    );
    assert_eq!(
        ledger.claim_tier(1, MasteryLane::Astral),
        Err(QuestClaimBoundsError::PremiumPassRequired { tier: 1 })
    );
    let _ = ledger
        .claim_tier(1, MasteryLane::Free)
        .expect("free tier 1 claims once");
    assert_eq!(
        ledger.claim_tier(1, MasteryLane::Free),
        Err(QuestClaimBoundsError::TierAlreadyClaimed {
            tier: 1,
            lane: MasteryLane::Free,
        })
    );

    let (next_free, next_astral) =
        try_claim_mastery_mask_pure(5, true, 0, 0, 5, MasteryLane::Astral)
            .expect("astral tier 5 claims once");
    assert_eq!(next_free, 0);
    assert_eq!(
        try_claim_mastery_mask_pure(5, true, next_free, next_astral, 5, MasteryLane::Astral),
        Err(QuestClaimBoundsError::TierAlreadyClaimed {
            tier: 5,
            lane: MasteryLane::Astral,
        })
    );
}

#[test]
fn lapidary_intaglio_track_keeps_zero_competitive_power_and_never_gates_starters() {
    for tier in default_intaglio_mastery_track() {
        for paid in [false, true] {
            assert_eq!(competitive_power_bonus_bps(tier.reward_kind, paid), 0);
            assert!(!reward_gates_starter_deck(tier.reward_kind, paid));
        }
    }
    assert_eq!(apply_xp_monotonic(u64::MAX - 2, 10), u64::MAX);
    assert!(mastery_level_for_xp(u64::MAX) <= MAX_INTAGLIO_MASTERY_LEVEL);
}

#[test]
fn progression_store_rejects_empty_player_tampered_envelopes_and_matches_showcase() {
    assert!(matches!(
        ProgressionStore::new("", 1, 0),
        Err(QuestsMasteryError::EmptyPlayerId)
    ));

    let mut store = ProgressionStore::new("player-g142", 1, 0).expect("valid store");
    let _ = store.record_event(&ProgressionEvent::PlayLands { count: 3 });

    let envelope = store.encode_envelope().expect("encode envelope");
    let restored =
        ProgressionStore::decode_and_verify_envelope(&envelope).expect("decode envelope");
    assert_eq!(restored.player_id, "player-g142");

    let mut bad_digest = envelope.clone();
    bad_digest.digest = bad_digest.digest.wrapping_add(1);
    assert!(matches!(
        ProgressionStore::decode_and_verify_envelope(&bad_digest),
        Err(QuestsMasteryError::DigestMismatch { .. })
    ));

    let mut bad_version = envelope;
    bad_version.schema_version = 999;
    assert!(matches!(
        ProgressionStore::decode_and_verify_envelope(&bad_version),
        Err(QuestsMasteryError::UnsupportedSchemaVersion { version: 999 })
    ));

    let s1 = showcase_quests_mastery_pass().expect("showcase 1 succeeds");
    let s2 = showcase_quests_mastery_pass().expect("showcase 2 succeeds");
    assert_eq!(s1, s2);
    let j1 = showcase_quests_mastery_pass_json().expect("json 1 succeeds");
    let j2 = showcase_quests_mastery_pass_json().expect("json 2 succeeds");
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
}
