//! Integration QA tests for `ef-meta-progression` covering mastery XP bounds,
//! Ascension & unlock monotonicity, cosmetic non-loss / shard guards, v1->v2
//! migration, tamper-evident saves, and deterministic digests.

#![forbid(unsafe_code)]

use ef_meta_progression::{
    AscensionModifiers, BASE_XP_PER_LEVEL, DEFAULT_MAX_PROGRESSION_LEVEL,
    HARD_MAX_PROGRESSION_LEVEL, MAX_ASCENSION, MAX_MMR, MAX_SINGLE_XP_AWARD, MIN_MMR,
    MIN_PROGRESSION_LEVEL, MetaProfile, MetaProfileV1, MetaProgressionError,
    SAVE_SCHEMA_VERSION_V1, SAVE_SCHEMA_VERSION_V2, SaveEnvelope, UNLOCK_TIER_COUNT, XpBoundError,
    award_xp_bounded_pure, checked_add_xp_pure, claim_unlock_tier_idempotent_pure,
    clamp_max_progression_level_pure, compute_envelope_digest, cumulative_xp_for_level_pure,
    decode_and_verify_meta_save, encode_meta_save, evaluate_meta_progression_showcase,
    expected_win_bps, level_for_xp_pure, migrate_envelope_v1_to_v2, unlock_next_ascension,
};

#[test]
fn xp_bounds_level_curve_and_unlock_tier_monotonicity_hold() {
    assert_eq!(clamp_max_progression_level_pure(0), MIN_PROGRESSION_LEVEL);
    assert_eq!(
        clamp_max_progression_level_pure(u16::MAX),
        HARD_MAX_PROGRESSION_LEVEL
    );

    // Cumulative XP is strictly non-decreasing across all levels up to cap.
    let mut prev_xp = 0_u64;
    for lvl in 1..=DEFAULT_MAX_PROGRESSION_LEVEL {
        let req = cumulative_xp_for_level_pure(lvl, DEFAULT_MAX_PROGRESSION_LEVEL);
        assert!(req >= prev_xp);
        prev_xp = req;
    }
    assert_eq!(
        level_for_xp_pure(BASE_XP_PER_LEVEL, DEFAULT_MAX_PROGRESSION_LEVEL),
        2
    );
    assert_eq!(
        level_for_xp_pure(u64::MAX, DEFAULT_MAX_PROGRESSION_LEVEL),
        DEFAULT_MAX_PROGRESSION_LEVEL
    );

    // Single XP award is clamped to MAX_SINGLE_XP_AWARD and saturates at u64::MAX.
    let bounded = award_xp_bounded_pure(0, u64::MAX, DEFAULT_MAX_PROGRESSION_LEVEL);
    assert_eq!(bounded.total_xp, MAX_SINGLE_XP_AWARD);
    let saturated = award_xp_bounded_pure(u64::MAX - 2, 100, DEFAULT_MAX_PROGRESSION_LEVEL);
    assert_eq!(saturated.total_xp, u64::MAX);
    assert_eq!(checked_add_xp_pure(u64::MAX - 1, 2, u64::MAX), None);

    // Unlock-tier claiming is monotonic, idempotent, and rejects OOB or under-leveled requests.
    assert_eq!(
        claim_unlock_tier_idempotent_pure(0, UNLOCK_TIER_COUNT, 100, 1),
        Err(XpBoundError::TierIndexOutOfRange {
            tier_index: UNLOCK_TIER_COUNT,
        })
    );
    assert_eq!(
        claim_unlock_tier_idempotent_pure(0, 2, 3, 5),
        Err(XpBoundError::TierLevelRequirementNotMet {
            current_level: 3,
            required_level: 5,
        })
    );
    let first = claim_unlock_tier_idempotent_pure(0, 2, 5, 5).expect("first claim");
    let second = claim_unlock_tier_idempotent_pure(first.next_mask, 2, 5, 5).expect("repeat");
    assert!(first.newly_claimed);
    assert!(!second.newly_claimed);
    assert_eq!(first.next_mask, second.next_mask);
}

#[test]
fn ascension_monotonicity_cosmetic_non_loss_and_ladder_bounds_hold() {
    // Ascension modifiers scale monotonically from A0 to A20 and clamp above MAX_ASCENSION.
    let mut prev = AscensionModifiers::for_level(0);
    for lvl in 1..=MAX_ASCENSION {
        let cur = AscensionModifiers::try_for_level(lvl).expect("valid level");
        assert!(cur.enemy_hp_pct >= prev.enemy_hp_pct);
        assert!(cur.elite_frequency_pct >= prev.elite_frequency_pct);
        assert!(cur.shop_cost_pct >= prev.shop_cost_pct);
        assert!(cur.curio_curse_risk >= prev.curio_curse_risk);
        for label in cur.unlocked_labels() {
            assert!(label.is_ascii());
        }
        prev = cur;
    }
    assert!(matches!(
        AscensionModifiers::try_for_level(MAX_ASCENSION + 1),
        Err(MetaProgressionError::InvalidAscensionLevel { .. })
    ));
    assert_eq!(
        AscensionModifiers::for_level(u8::MAX),
        AscensionModifiers::for_level(MAX_ASCENSION)
    );

    // Clearing an already-cleared lower Ascension never regresses max_ascension.
    assert_eq!(unlock_next_ascension(5, 2), 5);
    assert_eq!(unlock_next_ascension(5, 5), 6);
    assert_eq!(
        unlock_next_ascension(MAX_ASCENSION, MAX_ASCENSION),
        MAX_ASCENSION
    );

    // Cosmetics: cannot equip locked, cannot double-unlock, cannot overspend shards.
    let mut profile = MetaProfile::with_starting_shards("qa-stelle", 0);
    assert!(matches!(
        profile.equip_cosmetic("sleeve-express-ticket"),
        Err(MetaProgressionError::CosmeticLocked { .. })
    ));
    assert!(matches!(
        profile.unlock_cosmetic("sleeve-express-ticket"),
        Err(MetaProgressionError::InsufficientShards { .. })
    ));
    assert!(matches!(
        profile.unlock_cosmetic("missing-item"),
        Err(MetaProgressionError::CosmeticNotFound { .. })
    ));
    profile.grant_shards(u32::MAX);
    assert_eq!(profile.shards, u32::MAX);
    let _ = profile
        .unlock_cosmetic("sleeve-express-ticket")
        .expect("unlock");
    assert!(matches!(
        profile.unlock_cosmetic("sleeve-express-ticket"),
        Err(MetaProgressionError::CosmeticAlreadyUnlocked { .. })
    ));
    profile
        .equip_cosmetic("sleeve-express-ticket")
        .expect("equip unlocked");

    // Ladder win probability stays inside [0, 10_000] bps at extreme MMR deltas.
    assert!((0..=10_000).contains(&expected_win_bps(MIN_MMR - MAX_MMR)));
    assert!((0..=10_000).contains(&expected_win_bps(MAX_MMR - MIN_MMR)));
}

#[test]
fn save_tamper_guards_v1_migration_and_showcase_digest_are_deterministic() {
    let report_a = evaluate_meta_progression_showcase();
    let report_b = evaluate_meta_progression_showcase();
    assert_eq!(report_a, report_b);
    assert!(report_a.save_roundtrip_verified);
    assert_eq!(report_a.save_schema_version, SAVE_SCHEMA_VERSION_V2);
    assert_ne!(report_a.save_digest, 0);

    // Tampering payload or version fails closed with SaveDigestMismatch.
    let profile = MetaProfile::with_starting_shards("qa-save", 250);
    let env = encode_meta_save(&profile).expect("encode");
    let mut tampered = env.clone();
    tampered.payload_json.push(' ');
    assert!(matches!(
        decode_and_verify_meta_save(&tampered),
        Err(MetaProgressionError::SaveDigestMismatch { .. })
    ));

    // Unsupported schema version with valid digest fails closed.
    let bad_ver = SaveEnvelope {
        schema_version: 99,
        payload_json: "{}".to_owned(),
        digest: compute_envelope_digest(99, "{}"),
    };
    assert!(matches!(
        decode_and_verify_meta_save(&bad_ver),
        Err(MetaProgressionError::UnsupportedSchemaVersion { version: 99 })
    ));

    // Lossless v1 -> v2 envelope migration preserves shards, Ascension, and unlocked cosmetics.
    let v1 = MetaProfileV1 {
        player_id: "qa-legacy".to_owned(),
        shards: 420,
        mmr: 1650,
        wins: 12,
        losses: 4,
        max_ascension: 7,
        unlocked_cosmetic_ids: vec!["sleeve-express-ticket".to_owned()],
        wildcards: Default::default(),
    };
    let v1_json = serde_json::to_string(&v1).expect("v1 json");
    let v1_env = SaveEnvelope {
        schema_version: SAVE_SCHEMA_VERSION_V1,
        digest: compute_envelope_digest(SAVE_SCHEMA_VERSION_V1, &v1_json),
        payload_json: v1_json,
    };
    let v2_env = migrate_envelope_v1_to_v2(&v1_env).expect("migrate");
    assert_eq!(v2_env.schema_version, SAVE_SCHEMA_VERSION_V2);
    let decoded = decode_and_verify_meta_save(&v2_env).expect("decode migrated");
    assert_eq!(decoded.shards, 420);
    assert_eq!(decoded.max_ascension, 7);
    assert!(decoded.cosmetics["sleeve-express-ticket"].unlocked);
}
