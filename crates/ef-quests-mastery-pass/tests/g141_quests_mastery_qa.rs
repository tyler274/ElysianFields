#![forbid(unsafe_code)]

//! G141.33 QA suite for `ef-quests-mastery-pass`:
//! daily/weekly quest progression, reset and overflow caps, mastery pass reward
//! conservation and lane isolation, achievement provenance and non-P2W lapidary
//! tracks, tamper-evident envelope verification, and deterministic digests.

use std::collections::BTreeSet;

use ef_quests_mastery_pass::{
    DAILY_QUEST_SLOTS, DEFAULT_DAILY_REROLLS, IntaglioRewardKind, LapidaryDraftProgressionState,
    LapidaryTrackEvent, MAX_INTAGLIO_MASTERY_LEVEL, MAX_MASTERY_LEVEL, MasteryClaimLedger,
    MasteryLane, ProgressionStore, QuestCadence, QuestClaimBoundsError, QuestProgressRecord,
    QuestsMasteryError, SaveEnvelope, WEEKLY_QUEST_SLOTS, XP_PER_LEVEL, clamp_quest_progress_pure,
    competitive_power_bonus_bps, default_achievement_catalog, default_mastery_track,
    mastery_level_for_xp, reward_gates_starter_deck, showcase_quests_mastery_pass,
    try_claim_quest_pure,
};

#[test]
fn daily_weekly_quest_progression_overflow_reset_and_reroll_guards() {
    let mut store = ProgressionStore::new("player_qa", 0x51A7, 0).expect("valid store");
    assert_eq!(store.quests.dailies.len(), DAILY_QUEST_SLOTS);
    assert_eq!(store.quests.weeklies.len(), WEEKLY_QUEST_SLOTS);
    assert_eq!(store.quests.rerolls_remaining, DEFAULT_DAILY_REROLLS);

    let first_daily_id = store.quests.dailies[0].id.clone();
    let first_daily_target = store.quests.dailies[0].target;
    let first_weekly_id = store.quests.weeklies[0].id.clone();

    // Weekly quest cannot use daily reroll token.
    assert!(matches!(
        store.reroll_daily_quest(&first_weekly_id),
        Err(QuestsMasteryError::CannotRerollWeekly { .. })
    ));

    // Overflowing progress saturates cleanly to target; claiming twice fails closed.
    let applied = store
        .add_quest_progress(&first_daily_id, u32::MAX)
        .expect("progress clamped");
    assert_eq!(applied, first_daily_target);
    assert_eq!(store.quests.dailies[0].progress, first_daily_target);

    // Completed quest cannot be rerolled.
    assert!(matches!(
        store.reroll_daily_quest(&first_daily_id),
        Err(QuestsMasteryError::QuestNotRerollable { .. })
    ));

    let reward = store.claim_quest(&first_daily_id).expect("first claim ok");
    assert_eq!(store.wallet.stellar_jades, u64::from(reward.stellar_jades));
    assert_eq!(store.wallet.mastery_xp_total, u64::from(reward.mastery_xp));
    assert!(matches!(
        store.claim_quest(&first_daily_id),
        Err(QuestsMasteryError::QuestAlreadyClaimed { .. })
    ));

    // Rewinding or repeating day index is a strict no-op (prevents reset exploit).
    assert_eq!(store.rotate_to_day(0), (false, false));

    // Advancing to day 1 rotates dailies only; weeklies remain intact until day 7.
    assert_eq!(store.rotate_to_day(1), (true, false));
    assert_eq!(store.quests.rerolls_remaining, DEFAULT_DAILY_REROLLS);
    let weeklies_day1 = store.quests.weeklies.clone();
    assert_eq!(store.rotate_to_day(6), (true, false));
    assert_eq!(store.quests.weeklies, weeklies_day1);

    // Rerolling consumes the single daily token and rejects a second reroll.
    let reroll_target = store.quests.dailies[0].id.clone();
    let replacement = store
        .reroll_daily_quest(&reroll_target)
        .expect("daily reroll succeeds");
    assert_ne!(replacement.id, reroll_target);
    assert_eq!(store.quests.rerolls_remaining, 0);
    assert!(matches!(
        store.reroll_daily_quest(&replacement.id),
        Err(QuestsMasteryError::NoRerollsRemaining { day_index: 6 })
    ));

    // Advancing to day 7 rotates both dailies and weeklies.
    assert_eq!(store.rotate_to_day(7), (true, true));
    assert_eq!(store.quests.current_week, 1);

    // Pure bounds: zero-target quest fails closed and overflow progress clamps cleanly.
    assert_eq!(clamp_quest_progress_pure(10, u32::MAX, 0), (0, 0));
    assert_eq!(clamp_quest_progress_pure(u32::MAX, u32::MAX, 20), (20, 0));
    let zero_target = QuestProgressRecord::new(QuestCadence::Daily, 42, 0, 0);
    assert_eq!(
        try_claim_quest_pure(zero_target),
        Err(QuestClaimBoundsError::ZeroTarget)
    );
}

#[test]
fn mastery_pass_reward_conservation_lane_isolation_and_overflow() {
    let track = default_mastery_track();
    assert_eq!(track.len(), usize::from(MAX_MASTERY_LEVEL));
    let mut expected_free_jades = 0_u64;
    let mut expected_free_tokens = 0_u64;
    let mut expected_astral_jades = 0_u64;
    let mut expected_astral_tokens = 0_u64;
    for tier in &track {
        assert!(!tier.free_reward.bundle.is_empty());
        assert!(!tier.astral_reward.bundle.is_empty());
        expected_free_jades += u64::from(tier.free_reward.bundle.stellar_jades);
        expected_free_tokens += u64::from(tier.free_reward.bundle.cosmetic_tokens);
        expected_astral_jades += u64::from(tier.astral_reward.bundle.stellar_jades);
        expected_astral_tokens += u64::from(tier.astral_reward.bundle.cosmetic_tokens);
    }

    let mut store = ProgressionStore::new("player_mastery", 1, 0).expect("valid store");
    // Locked tier and missing Astral Pass fail closed.
    assert!(matches!(
        store.claim_mastery_reward(2, MasteryLane::Free),
        Err(QuestsMasteryError::MasteryLevelLocked {
            requested: 2,
            current: 1
        })
    ));
    assert!(matches!(
        store.claim_mastery_reward(1, MasteryLane::Astral),
        Err(QuestsMasteryError::AstralPassRequired { level: 1 })
    ));
    assert!(matches!(
        store.claim_mastery_reward(0, MasteryLane::Free),
        Err(QuestsMasteryError::InvalidMasteryLevel { level: 0, .. })
    ));
    assert!(matches!(
        store.claim_mastery_reward(MAX_MASTERY_LEVEL + 1, MasteryLane::Free),
        Err(QuestsMasteryError::InvalidMasteryLevel { .. })
    ));

    // Saturating u64::MAX XP caps cleanly at MAX_MASTERY_LEVEL with xp_into_level == 0.
    let gained = store.grant_mastery_xp(u64::MAX).expect("xp saturates");
    assert_eq!(gained, MAX_MASTERY_LEVEL - 1);
    assert_eq!(store.mastery.level, MAX_MASTERY_LEVEL);
    assert_eq!(store.mastery.xp_into_level, 0);
    assert!(store.validate_invariants().is_ok());

    // Claiming all Free lane rewards preserves exact reward sum and never touches Astral lane.
    let (free_bundle, _) = store.claim_all_mastery_rewards();
    assert_eq!(u64::from(free_bundle.stellar_jades), expected_free_jades);
    assert_eq!(u64::from(free_bundle.cosmetic_tokens), expected_free_tokens);
    assert!(store.mastery.claimed_astral_levels.is_empty());

    // Re-claiming yields empty bundle (zero double-claim).
    let (empty_bundle, empty_cosmetics) = store.claim_all_mastery_rewards();
    assert!(empty_bundle.is_empty());
    assert!(empty_cosmetics.is_empty());

    // Unlocking Astral lane claims strictly the remaining Astral rewards.
    store.unlock_astral_pass();
    let (astral_bundle, _) = store.claim_all_mastery_rewards();
    assert_eq!(
        u64::from(astral_bundle.stellar_jades),
        expected_astral_jades
    );
    assert_eq!(
        u64::from(astral_bundle.cosmetic_tokens),
        expected_astral_tokens
    );
    assert_eq!(
        store.wallet.stellar_jades,
        expected_free_jades + expected_astral_jades
    );
    assert_eq!(
        store.wallet.cosmetic_tokens,
        expected_free_tokens + expected_astral_tokens
    );

    // Compact bitmask ledger agrees with claimed track state and rejects duplicate claim.
    let mut ledger = MasteryClaimLedger::from_mastery_track_state(&store.mastery);
    assert!(ledger.invariants_hold());
    assert_eq!(
        ledger.claimed_count(MasteryLane::Free),
        u32::from(MAX_MASTERY_LEVEL)
    );
    assert_eq!(
        ledger.claimed_count(MasteryLane::Astral),
        u32::from(MAX_MASTERY_LEVEL)
    );
    assert_eq!(
        ledger.claim_tier(1, MasteryLane::Free),
        Err(QuestClaimBoundsError::TierAlreadyClaimed {
            tier: 1,
            lane: MasteryLane::Free
        })
    );
}

#[test]
fn achievements_dedup_provenance_and_lapidary_non_p2w() {
    let catalog = default_achievement_catalog();
    assert_eq!(catalog.len(), 18);
    let unique_ids: BTreeSet<&str> = catalog.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(unique_ids.len(), 18);

    let mut store = ProgressionStore::new("player_ach", 7, 2).expect("valid store");
    assert!(matches!(
        store.unlock_achievement("ach_cmd_first_victory", 100, "   "),
        Err(QuestsMasteryError::EmptyMatchProvenance { .. })
    ));
    let rew = store
        .unlock_achievement("ach_cmd_first_victory", 100, "pod-42")
        .expect("unlock succeeds");
    assert_eq!(store.wallet.stellar_jades, u64::from(rew.stellar_jades));
    assert!(matches!(
        store.unlock_achievement("ach_cmd_first_victory", 200, "pod-43"),
        Err(QuestsMasteryError::AchievementAlreadyUnlocked { .. })
    ));

    // Lapidary & Intaglio tracks never grant competitive power or gate starter decks.
    for v in 0..5_u8 {
        let kind = IntaglioRewardKind::from_u8_mod(v);
        assert_eq!(competitive_power_bonus_bps(kind, false), 0);
        assert_eq!(competitive_power_bonus_bps(kind, true), 0);
        assert!(!reward_gates_starter_deck(kind, false));
        assert!(!reward_gates_starter_deck(kind, true));
    }
    assert_eq!(mastery_level_for_xp(u64::MAX), MAX_INTAGLIO_MASTERY_LEVEL);

    let mut lap = LapidaryDraftProgressionState::default();
    for tier in &lap.mastery_tiers {
        assert_eq!(tier.competitive_power_bonus_bps, 0);
        assert!(!tier.gates_starter_deck);
    }

    // Severe rain threshold gates at 7_500 BPS.
    lap.apply_event(&LapidaryTrackEvent::WonInSevereRain {
        rain_intensity_bps: 7_499,
    });
    assert!(!lap.unlocked_titles.contains("Rainborne"));
    lap.apply_event(&LapidaryTrackEvent::WonInSevereRain {
        rain_intensity_bps: 7_500,
    });
    assert!(lap.unlocked_titles.contains("Rainborne"));

    let digest_a = lap.deterministic_digest();
    let digest_b = lap.deterministic_digest();
    assert_eq!(digest_a, digest_b);
}

#[test]
fn progression_store_envelope_tamper_guards_and_determinism() {
    assert!(matches!(
        ProgressionStore::new("   ", 1, 0),
        Err(QuestsMasteryError::EmptyPlayerId)
    ));

    let mut store = ProgressionStore::new("stelle", 0xBEEF, 3).expect("valid store");
    let _ = store.grant_mastery_xp(XP_PER_LEVEL * 2 + 500).unwrap();
    let env = store.encode_envelope().expect("encode envelope");
    let decoded =
        ProgressionStore::decode_and_verify_envelope(&env).expect("decode valid envelope");
    assert_eq!(decoded, store);

    // Tampered payload digest must fail closed.
    let bad_digest = SaveEnvelope {
        digest: env.digest.wrapping_add(1),
        ..env.clone()
    };
    assert!(matches!(
        ProgressionStore::decode_and_verify_envelope(&bad_digest),
        Err(QuestsMasteryError::DigestMismatch { .. })
    ));

    // Unsupported schema version must fail closed.
    let bad_ver = SaveEnvelope {
        schema_version: 99,
        ..env
    };
    assert!(matches!(
        ProgressionStore::decode_and_verify_envelope(&bad_ver),
        Err(QuestsMasteryError::UnsupportedSchemaVersion { version: 99 })
    ));

    // Corrupted invariant state must be rejected by validate_invariants().
    let mut corrupt = store.clone();
    corrupt.mastery.xp_into_level = XP_PER_LEVEL;
    assert!(matches!(
        corrupt.validate_invariants(),
        Err(QuestsMasteryError::InvariantViolation(_))
    ));

    // Oversized JSON payload must fail closed.
    let oversized = "x".repeat(512 * 1024 + 1);
    assert!(matches!(
        ProgressionStore::from_json(&oversized),
        Err(QuestsMasteryError::Serialization(_))
    ));

    // Showcase digest is strictly deterministic across runs.
    let s1 = showcase_quests_mastery_pass().expect("showcase 1");
    let s2 = showcase_quests_mastery_pass().expect("showcase 2");
    assert_eq!(s1, s2);
    assert!(s1.roundtrip_verified);
}
