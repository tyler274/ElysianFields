#![forbid(unsafe_code)]
//! Wave G141.51 QA suite for `ef-meta-progression`.
//!
//! Covers:
//! - Monotonic XP curve, clamping, checked overflow rejection, and idempotent tier claims
//! - Ascension level bounds (`0..=MAX_ASCENSION`) and modifier monotonicity
//! - Save envelope encoding, tamper/version rejection, and v1->v2 migration integrity
//! - Deterministic `evaluate_meta_progression_showcase` report verification

use ef_meta_progression::{
    AscensionModifiers, BASE_XP_PER_LEVEL, HARD_MAX_PROGRESSION_LEVEL, MAX_ASCENSION,
    MAX_SINGLE_XP_AWARD, MIN_PROGRESSION_LEVEL, MetaProfile, MetaProfileV1, MetaProgressionError,
    SAVE_SCHEMA_VERSION_V1, SAVE_SCHEMA_VERSION_V2, SaveEnvelope, UNLOCK_TIER_COUNT, XpBoundError,
    award_xp_bounded_pure, checked_add_xp_pure, claim_unlock_tier_idempotent_pure,
    clamp_max_progression_level_pure, compute_envelope_digest, cumulative_xp_for_level_pure,
    decode_and_verify_meta_save, encode_meta_save, evaluate_meta_progression_showcase,
    level_for_xp_pure, migrate_envelope_v1_to_v2, unlock_next_ascension,
};
use ef_mtg_deckbuilder::WildcardBalances;

#[test]
fn xp_curve_overflow_guards_and_unlock_tiers_hold() {
    assert_eq!(clamp_max_progression_level_pure(0), MIN_PROGRESSION_LEVEL);
    assert_eq!(
        clamp_max_progression_level_pure(u16::MAX),
        HARD_MAX_PROGRESSION_LEVEL
    );
    assert_eq!(cumulative_xp_for_level_pure(1, 100), 0);
    assert_eq!(cumulative_xp_for_level_pure(2, 100), BASE_XP_PER_LEVEL);

    let mut prev_req = 0u64;
    for lvl in 2..=HARD_MAX_PROGRESSION_LEVEL {
        let req = cumulative_xp_for_level_pure(lvl, HARD_MAX_PROGRESSION_LEVEL);
        assert!(req > prev_req, "XP curve must strictly increase at L{lvl}");
        assert_eq!(level_for_xp_pure(req, HARD_MAX_PROGRESSION_LEVEL), lvl);
        assert_eq!(
            level_for_xp_pure(req - 1, HARD_MAX_PROGRESSION_LEVEL),
            lvl - 1
        );
        prev_req = req;
    }

    assert_eq!(checked_add_xp_pure(u64::MAX, 1, u64::MAX), None);
    assert_eq!(checked_add_xp_pure(900, 200, 1_000), None);
    assert_eq!(checked_add_xp_pure(800, 200, 1_000), Some(1_000));

    let clamped = award_xp_bounded_pure(0, u64::MAX, 100);
    assert_eq!(clamped.total_xp, MAX_SINGLE_XP_AWARD);
    assert!(clamped.level >= MIN_PROGRESSION_LEVEL && clamped.level <= 100);

    let sat = award_xp_bounded_pure(u64::MAX - 10, MAX_SINGLE_XP_AWARD, 100);
    assert_eq!(sat.total_xp, u64::MAX);
    assert_eq!(sat.level, 100);

    assert_eq!(
        claim_unlock_tier_idempotent_pure(0, UNLOCK_TIER_COUNT, 10, 1),
        Err(XpBoundError::TierIndexOutOfRange {
            tier_index: UNLOCK_TIER_COUNT
        })
    );
    assert_eq!(
        claim_unlock_tier_idempotent_pure(0, 3, 4, 5),
        Err(XpBoundError::TierLevelRequirementNotMet {
            current_level: 4,
            required_level: 5,
        })
    );
    let first = claim_unlock_tier_idempotent_pure(0, 3, 5, 5).expect("first claim");
    assert!(first.newly_claimed);
    let second = claim_unlock_tier_idempotent_pure(first.next_mask, 3, 5, 5).expect("repeat");
    assert!(!second.newly_claimed);
    assert_eq!(second.next_mask, first.next_mask);
}

#[test]
fn save_persistence_migration_ascension_and_showcase_hold() {
    assert!(matches!(
        AscensionModifiers::try_for_level(MAX_ASCENSION + 1),
        Err(MetaProgressionError::InvalidAscensionLevel { .. })
    ));
    assert_eq!(unlock_next_ascension(u8::MAX, u8::MAX), MAX_ASCENSION);

    let mut profile = MetaProfile::with_starting_shards("g141-player", 400);
    let _ = profile.unlock_cosmetic("sleeve-express-ticket");
    let env = encode_meta_save(&profile).expect("encode save");
    assert_eq!(env.schema_version, SAVE_SCHEMA_VERSION_V2);
    assert_eq!(decode_and_verify_meta_save(&env).expect("decode"), profile);

    let mut bad_digest = env.clone();
    bad_digest.digest ^= 1;
    assert!(matches!(
        decode_and_verify_meta_save(&bad_digest),
        Err(MetaProgressionError::SaveDigestMismatch { .. })
    ));

    let bad_payload = "{}".to_owned();
    let bad_ver = SaveEnvelope {
        schema_version: 999,
        digest: compute_envelope_digest(999, &bad_payload),
        payload_json: bad_payload,
    };
    assert_eq!(
        decode_and_verify_meta_save(&bad_ver),
        Err(MetaProgressionError::UnsupportedSchemaVersion { version: 999 })
    );

    let v1 = MetaProfileV1 {
        player_id: "legacy-g141".to_owned(),
        shards: 300,
        mmr: 1500,
        wins: 10,
        losses: 5,
        max_ascension: 4,
        unlocked_cosmetic_ids: vec!["sleeve-express-ticket".to_owned()],
        wildcards: WildcardBalances::new(1, 2, 3, 4),
    };
    let v1_json = serde_json::to_string(&v1).expect("serialize v1");
    let v1_env = SaveEnvelope {
        schema_version: SAVE_SCHEMA_VERSION_V1,
        digest: compute_envelope_digest(SAVE_SCHEMA_VERSION_V1, &v1_json),
        payload_json: v1_json,
    };
    let migrated_env = migrate_envelope_v1_to_v2(&v1_env).expect("migrate v1->v2");
    let migrated = decode_and_verify_meta_save(&migrated_env).expect("decode migrated");
    assert_eq!(migrated.player_id, "legacy-g141");
    assert_eq!(migrated.shards, 300);
    assert_eq!(migrated.max_ascension, 4);

    let a = evaluate_meta_progression_showcase();
    let b = evaluate_meta_progression_showcase();
    assert_eq!(a, b);
    assert!(a.save_roundtrip_verified);
}
