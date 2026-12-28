//! Integration QA tests for `ef-quests-mastery-pass`.
//!
//! Covers daily/weekly quest rollover and reroll bounds, mastery XP and reward
//! conservation, duplicate-claim rejection, tamper-evident envelope checks,
//! and deterministic showcase digests.
#![forbid(unsafe_code)]

use ef_quests_mastery_pass::{
    DAILY_QUEST_SLOTS, DEFAULT_DAILY_REROLLS, MAX_MASTERY_LEVEL, MasteryLane,
    PROFILE_SCHEMA_VERSION, ProgressionStore, QuestsMasteryError, QuestsMasteryShowcase,
    SaveEnvelope, WEEKLY_QUEST_SLOTS, XP_PER_LEVEL, default_mastery_track,
    showcase_quests_mastery_pass, showcase_quests_mastery_pass_json,
};

#[test]
fn daily_weekly_rollover_reroll_bounds_and_period_idempotency() {
    let s_a = ProgressionStore::new("stelle-qa", 2026_0505, 0).expect("store a");
    let s_b = ProgressionStore::new("stelle-qa", 2026_0505, 0).expect("store b");
    assert_eq!(s_a.quests, s_b.quests);
    assert_eq!(s_a.quests.dailies.len(), DAILY_QUEST_SLOTS);
    assert_eq!(s_a.quests.weeklies.len(), WEEKLY_QUEST_SLOTS);
    assert_eq!(s_a.quests.rerolls_remaining, DEFAULT_DAILY_REROLLS);

    let mut store = s_a;
    // Same day and backward day are no-ops.
    assert_eq!(store.rotate_to_day(0), (false, false));
    // Day 6 stays inside week 0: only daily rotates.
    assert_eq!(store.rotate_to_day(6), (true, false));
    assert_eq!(store.quests.current_day, 6);
    assert_eq!(store.quests.current_week, 0);
    // Backward day never regresses state.
    assert_eq!(store.rotate_to_day(3), (false, false));
    assert_eq!(store.quests.current_day, 6);

    // Day 7 rolls both daily and weekly quests and refills rerolls.
    let weekly_id = store.quests.weeklies[0].id.clone();
    assert!(matches!(
        store.reroll_daily_quest(&weekly_id),
        Err(QuestsMasteryError::CannotRerollWeekly { .. })
    ));

    let daily_id = store.quests.dailies[0].id.clone();
    let _replacement = store.reroll_daily_quest(&daily_id).expect("reroll daily");
    assert_eq!(store.quests.rerolls_remaining, 0);
    assert!(matches!(
        store.reroll_daily_quest(&store.quests.dailies[1].id.clone()),
        Err(QuestsMasteryError::NoRerollsRemaining { day_index: 6 })
    ));

    assert_eq!(store.rotate_to_day(7), (true, true));
    assert_eq!(store.quests.current_day, 7);
    assert_eq!(store.quests.current_week, 1);
    assert_eq!(store.quests.rerolls_remaining, DEFAULT_DAILY_REROLLS);

    // Completed quest cannot be rerolled.
    let qid = store.quests.dailies[0].id.clone();
    let target = store.quests.dailies[0].target;
    let _ = store.add_quest_progress(&qid, target).expect("complete");
    assert!(matches!(
        store.reroll_daily_quest(&qid),
        Err(QuestsMasteryError::QuestNotRerollable { .. })
    ));
}

#[test]
fn quest_claim_conservation_and_duplicate_claim_rejection() {
    let mut store = ProgressionStore::new("march-qa", 99, 10).expect("store");
    let qid = store.quests.dailies[0].id.clone();
    let target = store.quests.dailies[0].target;
    let expected_reward = store.quests.dailies[0].reward.clone();

    assert!(matches!(
        store.claim_quest("missing_quest"),
        Err(QuestsMasteryError::QuestNotFound { .. })
    ));
    assert!(matches!(
        store.claim_quest(&qid),
        Err(QuestsMasteryError::QuestIncomplete { progress: 0, .. })
    ));
    assert!(matches!(
        store.add_quest_progress(&qid, 0),
        Err(QuestsMasteryError::ZeroAmount { .. })
    ));

    let applied = store
        .add_quest_progress(&qid, target.saturating_add(50))
        .expect("complete quest");
    assert_eq!(applied, target);

    let claimed = store.claim_quest(&qid).expect("first claim");
    assert_eq!(claimed, expected_reward);
    assert_eq!(
        store.wallet.stellar_jades,
        u64::from(expected_reward.stellar_jades)
    );
    assert_eq!(
        store.wallet.mastery_xp_total,
        u64::from(expected_reward.mastery_xp)
    );
    assert_eq!(
        store.wallet.cosmetic_tokens,
        u64::from(expected_reward.cosmetic_tokens)
    );
    assert_eq!(
        store.mastery.lifetime_xp,
        u64::from(expected_reward.mastery_xp)
    );

    // Duplicate claim fails closed without mutating wallet or XP.
    let wallet_before = store.wallet.clone();
    assert!(matches!(
        store.claim_quest(&qid),
        Err(QuestsMasteryError::QuestAlreadyClaimed { .. })
    ));
    assert_eq!(store.wallet, wallet_before);
}

#[test]
fn mastery_track_reward_conservation_and_claim_all_idempotency() {
    let track = default_mastery_track();
    assert_eq!(track.len(), MAX_MASTERY_LEVEL as usize);
    for (idx, tier) in track.iter().enumerate() {
        assert_eq!(tier.level as usize, idx + 1);
    }

    let mut store = ProgressionStore::new("dan-heng-qa", 7, 1).expect("store");
    assert!(matches!(
        store.grant_mastery_xp(0),
        Err(QuestsMasteryError::ZeroAmount { .. })
    ));
    assert!(matches!(
        store.claim_mastery_reward(0, MasteryLane::Free),
        Err(QuestsMasteryError::InvalidMasteryLevel { level: 0, .. })
    ));
    assert!(matches!(
        store.claim_mastery_reward(MAX_MASTERY_LEVEL + 1, MasteryLane::Free),
        Err(QuestsMasteryError::InvalidMasteryLevel { .. })
    ));
    assert!(matches!(
        store.claim_mastery_reward(1, MasteryLane::Astral),
        Err(QuestsMasteryError::AstralPassRequired { level: 1 })
    ));

    let gained = store
        .grant_mastery_xp(XP_PER_LEVEL * 4)
        .expect("grant 4 levels");
    assert_eq!(gained, 4);
    assert_eq!(store.mastery.level, 5);
    assert_eq!(store.mastery.xp_into_level, 0);

    let expected_free_jades: u64 = track[..5]
        .iter()
        .map(|t| u64::from(t.free_reward.bundle.stellar_jades))
        .sum();
    let expected_astral_jades: u64 = track[..5]
        .iter()
        .map(|t| u64::from(t.astral_reward.bundle.stellar_jades))
        .sum();

    let (free_bundle, _) = store.claim_all_mastery_rewards();
    assert_eq!(u64::from(free_bundle.stellar_jades), expected_free_jades);
    assert_eq!(store.wallet.stellar_jades, expected_free_jades);

    // Repeating claim-all yields zero rewards.
    let (empty_bundle, empty_cosmetics) = store.claim_all_mastery_rewards();
    assert!(empty_bundle.is_empty());
    assert!(empty_cosmetics.is_empty());

    // Unlocking Astral Pass claims only the Astral lane with zero free double-claim.
    store.unlock_astral_pass();
    let (astral_bundle, _) = store.claim_all_mastery_rewards();
    assert_eq!(
        u64::from(astral_bundle.stellar_jades),
        expected_astral_jades
    );
    assert_eq!(
        store.wallet.stellar_jades,
        expected_free_jades + expected_astral_jades
    );
    store.validate_invariants().expect("invariants hold");
}

#[test]
fn store_invariants_envelope_tamper_rejection_and_showcase_determinism() {
    assert!(matches!(
        ProgressionStore::new("   ", 1, 0),
        Err(QuestsMasteryError::EmptyPlayerId)
    ));

    let store = ProgressionStore::new("himeko-qa", 42, 3).expect("store");
    let env = store.encode_envelope().expect("encode envelope");
    assert_eq!(env.schema_version, PROFILE_SCHEMA_VERSION);
    assert_eq!(env.digest, store.digest().expect("digest"));

    let restored = ProgressionStore::decode_and_verify_envelope(&env).expect("decode verified");
    assert_eq!(restored, store);

    let bad_ver = SaveEnvelope {
        schema_version: PROFILE_SCHEMA_VERSION + 1,
        ..env.clone()
    };
    assert!(matches!(
        ProgressionStore::decode_and_verify_envelope(&bad_ver),
        Err(QuestsMasteryError::UnsupportedSchemaVersion { .. })
    ));

    let bad_digest = SaveEnvelope {
        digest: env.digest ^ 0x5A,
        ..env.clone()
    };
    assert!(matches!(
        ProgressionStore::decode_and_verify_envelope(&bad_digest),
        Err(QuestsMasteryError::DigestMismatch { .. })
    ));

    let bad_payload = SaveEnvelope {
        payload_json: env.payload_json.replace("himeko-qa", "tampered"),
        ..env
    };
    assert!(matches!(
        ProgressionStore::decode_and_verify_envelope(&bad_payload),
        Err(QuestsMasteryError::DigestMismatch { .. })
    ));

    let s1 = showcase_quests_mastery_pass().expect("showcase 1");
    let s2 = showcase_quests_mastery_pass().expect("showcase 2");
    assert_eq!(s1, s2);
    let j1 = showcase_quests_mastery_pass_json().expect("showcase json 1");
    let j2 = showcase_quests_mastery_pass_json().expect("showcase json 2");
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
    let decoded: QuestsMasteryShowcase = serde_json::from_str(&j1).expect("deserialize showcase");
    assert_eq!(decoded, s1);
}
