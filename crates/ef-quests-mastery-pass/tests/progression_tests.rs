//! Comprehensive tests for `ef-quests-mastery-pass` covering quests, mastery
//! track, achievements, anti-duplicate/anti-negative invariants, JSON persistence,
//! FNV-1a 64-bit digests, and showcase flow.

use std::collections::BTreeSet;

use ef_quests_mastery_pass::{
    AchievementCategory, ColorIdentity, DAILY_QUEST_SLOTS, MAX_MASTERY_LEVEL, MasteryLane,
    PROFILE_SCHEMA_VERSION, ProgressionEvent, ProgressionStore, QuestCadence, QuestsMasteryError,
    SaveEnvelope, WEEKLY_QUEST_SLOTS, XP_PER_LEVEL, default_achievement_catalog,
    default_daily_quest_templates, default_mastery_track, default_weekly_quest_templates, fnv1a_64,
    showcase_quests_mastery_pass, showcase_quests_mastery_pass_json,
};

fn fresh_store() -> ProgressionStore {
    ProgressionStore::new("player_alpha", 42, 0).expect("valid store")
}

#[test]
fn t01_new_store_rejects_empty_player_id() {
    assert_eq!(
        ProgressionStore::new("   ", 1, 0),
        Err(QuestsMasteryError::EmptyPlayerId)
    );
}

#[test]
fn t02_initial_rotation_populates_expected_slots() {
    let store = fresh_store();
    assert_eq!(store.quests.dailies.len(), DAILY_QUEST_SLOTS);
    assert_eq!(store.quests.weeklies.len(), WEEKLY_QUEST_SLOTS);
    assert_eq!(store.quests.rerolls_remaining, 1);
    assert!(
        store
            .quests
            .dailies
            .iter()
            .all(|q| q.cadence == QuestCadence::Daily)
    );
    assert!(
        store
            .quests
            .weeklies
            .iter()
            .all(|q| q.cadence == QuestCadence::Weekly)
    );
}

#[test]
fn t03_rotation_is_deterministic_for_same_seed_and_day() {
    let a = ProgressionStore::new("p1", 1337, 12).expect("store a");
    let b = ProgressionStore::new("p1", 1337, 12).expect("store b");
    assert_eq!(a.quests.dailies, b.quests.dailies);
    assert_eq!(a.quests.weeklies, b.quests.weeklies);
}

#[test]
fn t04_daily_rotation_resets_reroll_while_preserving_week_within_same_week() {
    let mut store = fresh_store();
    let old_daily_id = store.quests.dailies[0].id.clone();
    let _ = store.reroll_daily_quest(&old_daily_id).expect("reroll ok");
    assert_eq!(store.quests.rerolls_remaining, 0);

    let week_before = store.quests.weeklies.clone();
    let (daily_rot, weekly_rot) = store.rotate_to_day(3);
    assert!(daily_rot);
    assert!(!weekly_rot);
    assert_eq!(store.quests.rerolls_remaining, 1);
    assert_eq!(store.quests.weeklies, week_before);
}

#[test]
fn t05_weekly_rotation_triggers_on_new_week_boundary() {
    let mut store = fresh_store();
    let (daily_rot, weekly_rot) = store.rotate_to_day(7);
    assert!(daily_rot);
    assert!(weekly_rot);
    assert_eq!(store.quests.current_week, 1);
    assert!(store.quests.weeklies.iter().all(|q| q.assigned_period == 1));
}

#[test]
fn t06_rotation_to_same_or_earlier_day_is_noop() {
    let mut store = ProgressionStore::new("p1", 99, 10).expect("store");
    let before = store.quests.clone();
    assert_eq!(store.rotate_to_day(10), (false, false));
    assert_eq!(store.rotate_to_day(5), (false, false));
    assert_eq!(store.quests, before);
}

#[test]
fn t07_quest_progress_clamps_to_target() {
    let mut store = fresh_store();
    let qid = store.quests.dailies[0].id.clone();
    let target = store.quests.dailies[0].target;
    let applied = store
        .add_quest_progress(&qid, target.saturating_add(500))
        .expect("progress ok");
    assert_eq!(applied, target);
    let q = store.quests.find(&qid).expect("quest exists");
    assert_eq!(q.progress, target);
    assert!(q.is_complete());
    assert_eq!(store.add_quest_progress(&qid, 10).expect("noop ok"), 0);
}

#[test]
fn t08_zero_quest_progress_rejected() {
    let mut store = fresh_store();
    let qid = store.quests.dailies[0].id.clone();
    assert!(matches!(
        store.add_quest_progress(&qid, 0),
        Err(QuestsMasteryError::ZeroAmount { .. })
    ));
}

#[test]
fn t09_claim_incomplete_quest_rejected() {
    let mut store = fresh_store();
    let qid = store.quests.dailies[0].id.clone();
    assert!(matches!(
        store.claim_quest(&qid),
        Err(QuestsMasteryError::QuestIncomplete { .. })
    ));
}

#[test]
fn t10_claim_once_quest_grants_wallet_and_xp_and_rejects_duplicate() {
    let mut store = fresh_store();
    let qid = store.quests.dailies[0].id.clone();
    let target = store.quests.dailies[0].target;
    let expected = store.quests.dailies[0].reward.clone();
    let _ = store.add_quest_progress(&qid, target).expect("complete");

    let granted = store.claim_quest(&qid).expect("claim once");
    assert_eq!(granted, expected);
    assert_eq!(
        store.wallet.stellar_jades,
        u64::from(expected.stellar_jades)
    );
    assert_eq!(
        store.wallet.mastery_xp_total,
        u64::from(expected.mastery_xp)
    );
    assert_eq!(store.mastery.lifetime_xp, u64::from(expected.mastery_xp));

    assert_eq!(
        store.claim_quest(&qid),
        Err(QuestsMasteryError::QuestAlreadyClaimed { quest_id: qid })
    );
}

#[test]
fn t11_daily_reroll_replaces_with_distinct_template_and_enforces_limit() {
    let mut store = fresh_store();
    let original_ids: BTreeSet<String> =
        store.quests.dailies.iter().map(|q| q.id.clone()).collect();
    let target_id = store.quests.dailies[0].id.clone();
    let replacement = store.reroll_daily_quest(&target_id).expect("reroll ok");
    assert!(!original_ids.contains(&replacement.id));
    assert_eq!(store.quests.rerolls_remaining, 0);

    let second_id = store.quests.dailies[1].id.clone();
    assert_eq!(
        store.reroll_daily_quest(&second_id),
        Err(QuestsMasteryError::NoRerollsRemaining { day_index: 0 })
    );
}

#[test]
fn t12_reroll_rejects_weekly_and_completed_quests() {
    let mut store = fresh_store();
    let weekly_id = store.quests.weeklies[0].id.clone();
    assert_eq!(
        store.reroll_daily_quest(&weekly_id),
        Err(QuestsMasteryError::CannotRerollWeekly {
            quest_id: weekly_id
        })
    );

    let daily_id = store.quests.dailies[0].id.clone();
    let target = store.quests.dailies[0].target;
    let _ = store
        .add_quest_progress(&daily_id, target)
        .expect("complete");
    assert_eq!(
        store.reroll_daily_quest(&daily_id),
        Err(QuestsMasteryError::QuestNotRerollable { quest_id: daily_id })
    );
}

#[test]
fn t13_event_routing_matches_all_quest_families() {
    let daily_ids: BTreeSet<String> = default_daily_quest_templates()
        .into_iter()
        .map(|t| t.id)
        .collect();
    let weekly_ids: BTreeSet<String> = default_weekly_quest_templates()
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert!(daily_ids.len() >= 8);
    assert!(weekly_ids.len() >= 7);

    let mut store = fresh_store();
    let _ = store.record_event(&ProgressionEvent::PlayLands { count: 100 });
    let _ = store.record_event(&ProgressionEvent::CastCommander { count: 10 });
    let _ = store.record_event(&ProgressionEvent::CompleteCommanderPod { won: true });
    let _ = store.record_event(&ProgressionEvent::CastSpellsOfColor {
        color: ColorIdentity::Blue,
        count: 50,
    });
    let _ = store.record_event(&ProgressionEvent::CastSpellsOfColor {
        color: ColorIdentity::Red,
        count: 50,
    });
    let _ = store.record_event(&ProgressionEvent::CastSpellsOfColor {
        color: ColorIdentity::Black,
        count: 50,
    });
    let _ = store.record_event(&ProgressionEvent::CombatDamage { amount: 250 });
    let _ = store.record_event(&ProgressionEvent::CompleteRoguelikeStage { count: 10 });
    let _ = store.record_event(&ProgressionEvent::PlayStoryChapter { count: 5 });
    let _ = store.record_event(&ProgressionEvent::CompleteLimitedEvent { count: 2 });

    for q in store
        .quests
        .dailies
        .iter()
        .chain(store.quests.weeklies.iter())
    {
        assert!(q.progress > 0, "expected progress on quest {}", q.id);
    }
}

#[test]
fn t14_mastery_track_has_50_levels_and_cosmetic_refs() {
    let track = default_mastery_track();
    assert_eq!(track.len(), usize::from(MAX_MASTERY_LEVEL));
    assert_eq!(track.first().expect("first").level, 1);
    assert_eq!(track.last().expect("last").level, 50);

    let prefixes = ["sleeve:", "playmat:", "avatar:", "title:"];
    let mut found_cosmetics = 0usize;
    for tier in &track {
        for reward in [&tier.free_reward, &tier.astral_reward] {
            if let Some(ref id) = reward.cosmetic_unlock_id {
                assert!(
                    prefixes.iter().any(|p| id.starts_with(p)),
                    "cosmetic id `{id}` missing slot prefix"
                );
                assert!(reward.cosmetic_slot.is_some());
                found_cosmetics += 1;
            }
        }
    }
    assert!(found_cosmetics >= 10);
}

#[test]
fn t15_mastery_linear_xp_rollover_multi_level() {
    let mut store = fresh_store();
    let gained = store
        .grant_mastery_xp(XP_PER_LEVEL * 4 + 350)
        .expect("xp ok");
    assert_eq!(gained, 4);
    assert_eq!(store.mastery.level, 5);
    assert_eq!(store.mastery.xp_into_level, 350);
    assert_eq!(store.mastery.lifetime_xp, 4_350);
}

#[test]
fn t16_mastery_caps_at_level_50_and_zeroes_remainder() {
    let mut store = fresh_store();
    let gained = store.grant_mastery_xp(XP_PER_LEVEL * 120).expect("xp ok");
    assert_eq!(gained, 49);
    assert_eq!(store.mastery.level, MAX_MASTERY_LEVEL);
    assert_eq!(store.mastery.xp_into_level, 0);
    assert_eq!(store.mastery.lifetime_xp, XP_PER_LEVEL * 120);

    let extra = store.grant_mastery_xp(500).expect("extra xp ok");
    assert_eq!(extra, 0);
    assert_eq!(store.mastery.level, MAX_MASTERY_LEVEL);
    assert_eq!(store.mastery.xp_into_level, 0);
}

#[test]
fn t17_zero_mastery_xp_rejected() {
    let mut store = fresh_store();
    assert!(matches!(
        store.grant_mastery_xp(0),
        Err(QuestsMasteryError::ZeroAmount { .. })
    ));
}

#[test]
fn t18_mastery_astral_lane_requires_unlock() {
    let mut store = fresh_store();
    assert_eq!(
        store.claim_mastery_reward(1, MasteryLane::Astral),
        Err(QuestsMasteryError::AstralPassRequired { level: 1 })
    );

    store.unlock_astral_pass();
    let reward = store
        .claim_mastery_reward(1, MasteryLane::Astral)
        .expect("astral unlocked");
    assert_eq!(
        reward.cosmetic_unlock_id.as_deref(),
        Some("sleeve:express_starlight")
    );
    assert!(
        store
            .mastery
            .unlocked_cosmetics
            .contains("sleeve:express_starlight")
    );
}

#[test]
fn t19_mastery_rejects_locked_invalid_and_duplicate_claims() {
    let mut store = fresh_store();
    assert_eq!(
        store.claim_mastery_reward(0, MasteryLane::Free),
        Err(QuestsMasteryError::InvalidMasteryLevel { level: 0, max: 50 })
    );
    assert_eq!(
        store.claim_mastery_reward(51, MasteryLane::Free),
        Err(QuestsMasteryError::InvalidMasteryLevel { level: 51, max: 50 })
    );
    assert_eq!(
        store.claim_mastery_reward(5, MasteryLane::Free),
        Err(QuestsMasteryError::MasteryLevelLocked {
            requested: 5,
            current: 1
        })
    );
    let _ = store
        .claim_mastery_reward(1, MasteryLane::Free)
        .expect("level 1 free");
    assert_eq!(
        store.claim_mastery_reward(1, MasteryLane::Free),
        Err(QuestsMasteryError::MasteryRewardAlreadyClaimed {
            level: 1,
            lane: MasteryLane::Free
        })
    );
}

#[test]
fn t20_mastery_claim_all_collects_free_and_astral_without_duplicating() {
    let mut store = fresh_store();
    let _ = store.grant_mastery_xp(XP_PER_LEVEL * 10).expect("xp");
    let (free_bundle, free_cosmetics) = store.claim_all_mastery_rewards();
    assert!(free_bundle.stellar_jades > 0);
    assert!(free_cosmetics.contains(&"title:express_passenger".to_owned()));

    let (noop_bundle, noop_cosmetics) = store.claim_all_mastery_rewards();
    assert!(noop_bundle.is_empty());
    assert!(noop_cosmetics.is_empty());

    store.unlock_astral_pass();
    let (astral_bundle, astral_cosmetics) = store.claim_all_mastery_rewards();
    assert!(astral_bundle.stellar_jades > 0);
    assert!(astral_cosmetics.contains(&"sleeve:express_starlight".to_owned()));
    assert!(astral_cosmetics.contains(&"avatar:stelle_bat".to_owned()));
}

#[test]
fn t21_achievement_catalog_covers_all_six_categories_with_18_entries() {
    let catalog = default_achievement_catalog();
    assert!(catalog.len() >= 12);
    assert_eq!(catalog.len(), 18);
    let categories: BTreeSet<AchievementCategory> = catalog.iter().map(|a| a.category).collect();
    assert_eq!(categories.len(), 6);
    let ids: BTreeSet<&str> = catalog.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids.len(), catalog.len());
}

#[test]
fn t22_achievement_unlock_records_provenance_and_blocks_duplicate() {
    let mut store = fresh_store();
    let reward = store
        .unlock_achievement("ach_cmd_first_victory", 1_760_001_234, "match-pod-99")
        .expect("unlock ok");
    assert!(reward.stellar_jades > 0);
    assert!(store.achievements.is_unlocked("ach_cmd_first_victory"));

    let prov = store
        .achievements
        .provenance("ach_cmd_first_victory")
        .expect("provenance exists");
    assert_eq!(prov.unlocked_at_unix, 1_760_001_234);
    assert_eq!(prov.match_id, "match-pod-99");

    assert_eq!(
        store.unlock_achievement("ach_cmd_first_victory", 1_760_009_999, "match-pod-100"),
        Err(QuestsMasteryError::AchievementAlreadyUnlocked {
            achievement_id: "ach_cmd_first_victory".to_owned()
        })
    );
}

#[test]
fn t23_achievement_rejects_unknown_id_and_empty_match_provenance() {
    let mut store = fresh_store();
    assert_eq!(
        store.unlock_achievement("ach_nonexistent", 10, "m1"),
        Err(QuestsMasteryError::AchievementNotFound {
            achievement_id: "ach_nonexistent".to_owned()
        })
    );
    assert_eq!(
        store.unlock_achievement("ach_draft_trophy", 10, "   "),
        Err(QuestsMasteryError::EmptyMatchProvenance {
            achievement_id: "ach_draft_trophy".to_owned()
        })
    );
}

#[test]
fn t24_json_roundtrip_is_lossless() {
    let mut store = fresh_store();
    let _ = store.record_event(&ProgressionEvent::PlayLands { count: 25 });
    store.unlock_astral_pass();
    let _ = store.grant_mastery_xp(5_250).expect("xp");
    let _ = store.claim_all_mastery_rewards();
    let _ = store
        .unlock_achievement("ach_rogue_first_clear", 1_760_005_000, "run-42")
        .expect("unlock");

    let json = store.to_json().expect("serialize");
    let decoded = ProgressionStore::from_json(&json).expect("deserialize");
    assert_eq!(decoded, store);
    assert_eq!(
        decoded.digest().expect("digest"),
        store.digest().expect("digest")
    );
}

#[test]
fn t25_envelope_fnv1a_digest_detects_tampering_and_bad_version() {
    let store = fresh_store();
    let mut envelope = store.encode_envelope().expect("encode");
    assert_eq!(envelope.schema_version, PROFILE_SCHEMA_VERSION);
    assert_eq!(
        ProgressionStore::decode_and_verify_envelope(&envelope).expect("verify"),
        store
    );

    let mut tampered = envelope.clone();
    tampered.payload_json = tampered
        .payload_json
        .replace("\"stellar_jades\":0", "\"stellar_jades\":999999");
    assert!(matches!(
        ProgressionStore::decode_and_verify_envelope(&tampered),
        Err(QuestsMasteryError::DigestMismatch { .. })
    ));

    envelope.schema_version = 99;
    assert_eq!(
        ProgressionStore::decode_and_verify_envelope(&envelope),
        Err(QuestsMasteryError::UnsupportedSchemaVersion { version: 99 })
    );
}

#[test]
fn t26_fnv1a_64_matches_known_reference_vectors() {
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    assert_eq!(
        SaveEnvelope::compute_digest(PROFILE_SCHEMA_VERSION, "{}"),
        SaveEnvelope::compute_digest(PROFILE_SCHEMA_VERSION, "{}")
    );
}

#[test]
fn t27_invariants_reject_corrupted_state() {
    let mut dup_quest = fresh_store();
    let dup = dup_quest.quests.dailies[0].clone();
    dup_quest.quests.dailies.push(dup);
    assert!(matches!(
        dup_quest.validate_invariants(),
        Err(QuestsMasteryError::InvariantViolation(_))
    ));

    let mut bad_claim = fresh_store();
    bad_claim.quests.dailies[0].claimed = true;
    assert!(matches!(
        bad_claim.validate_invariants(),
        Err(QuestsMasteryError::InvariantViolation(_))
    ));

    let mut bad_astral = fresh_store();
    bad_astral.mastery.claimed_astral_levels.insert(1);
    assert!(matches!(
        bad_astral.validate_invariants(),
        Err(QuestsMasteryError::InvariantViolation(_))
    ));

    let mut bad_xp = fresh_store();
    bad_xp.mastery.level = MAX_MASTERY_LEVEL;
    bad_xp.mastery.xp_into_level = 1;
    assert!(matches!(
        bad_xp.validate_invariants(),
        Err(QuestsMasteryError::InvariantViolation(_))
    ));
}

#[test]
fn t28_showcase_runs_deterministically_and_verifies_roundtrip() {
    let first = showcase_quests_mastery_pass().expect("showcase 1");
    let second = showcase_quests_mastery_pass().expect("showcase 2");
    assert_eq!(first, second);
    assert!(first.roundtrip_verified);
    assert_eq!(first.daily_count, DAILY_QUEST_SLOTS);
    assert_eq!(first.weekly_count, WEEKLY_QUEST_SLOTS);
    assert!(first.mastery_level >= 13);
    assert!(first.unlocked_cosmetics_count >= 3);
    assert_eq!(first.unlocked_achievements_count, 3);
    assert!(first.stellar_jades > 0);
    assert!(first.profile_digest != 0);

    let json = showcase_quests_mastery_pass_json().expect("showcase json");
    assert!(json.contains("\"roundtrip_verified\": true"));
}

#[test]
fn t29_catalog_and_showcase_are_ascii_safe_and_deterministic() {
    for template in default_daily_quest_templates()
        .into_iter()
        .chain(default_weekly_quest_templates())
    {
        assert!(
            template.id.is_ascii(),
            "non-ASCII quest id: {:?}",
            template.id
        );
        assert!(
            template.title.is_ascii(),
            "non-ASCII quest title: {:?}",
            template.title
        );
    }

    for ach in default_achievement_catalog() {
        assert!(ach.id.is_ascii(), "non-ASCII achievement id: {:?}", ach.id);
        assert!(
            ach.title.is_ascii(),
            "non-ASCII achievement title: {:?}",
            ach.title
        );
        assert!(
            ach.description.is_ascii(),
            "non-ASCII achievement description: {:?}",
            ach.description
        );
    }

    for tier in default_mastery_track() {
        for cosmetic in [
            tier.free_reward.cosmetic_unlock_id,
            tier.astral_reward.cosmetic_unlock_id,
        ]
        .into_iter()
        .flatten()
        {
            assert!(
                cosmetic.is_ascii(),
                "non-ASCII cosmetic unlock id: {cosmetic:?}"
            );
        }
    }

    let first = showcase_quests_mastery_pass().expect("showcase 1");
    let second = showcase_quests_mastery_pass().expect("showcase 2");
    assert_eq!(first, second);

    let first_json = showcase_quests_mastery_pass_json().expect("showcase json 1");
    let second_json = showcase_quests_mastery_pass_json().expect("showcase json 2");
    assert_eq!(first_json, second_json);
    assert!(
        first_json.is_ascii(),
        "showcase JSON contains non-ASCII chars"
    );

    let store_a = fresh_store();
    let store_b = fresh_store();
    let env_a = store_a.encode_envelope().expect("env a");
    let env_b = store_b.encode_envelope().expect("env b");
    assert_eq!(env_a, env_b);
    assert!(
        env_a.payload_json.is_ascii(),
        "envelope payload JSON contains non-ASCII chars"
    );
    let restored = ProgressionStore::decode_and_verify_envelope(&env_a).expect("decode env");
    assert_eq!(restored, store_a);
}
