#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-meta-progression`.

use ef_meta_progression::{
    LadderRating, MAX_ASCENSION, MAX_MMR, MIN_MMR, MetaProfile, MetaProfileV1,
    MetaProgressionError, SAVE_SCHEMA_VERSION_V2, SaveEnvelope, compute_envelope_digest,
    decode_and_verify_meta_save, encode_meta_save, expected_win_bps, migrate_v1_to_v2,
    record_match_result,
};

#[test]
fn expected_win_bps_and_record_match_result_handle_i32_extremes() {
    assert_eq!(expected_win_bps(i32::MIN), 50);
    assert_eq!(expected_win_bps(i32::MAX), 9950);

    let mut rating = LadderRating::new();
    rating.mmr = i32::MIN;
    let delta = record_match_result(&mut rating, i32::MAX, true);
    assert!((MIN_MMR..=MAX_MMR).contains(&delta.new_mmr));
    assert_eq!(delta.mmr_delta, delta.new_mmr.saturating_sub(delta.old_mmr));
}

#[test]
fn ascension_clear_rewards_clamp_above_max_ascension() {
    let mut profile = MetaProfile::new("audit-player");
    let grant = profile.grant_ascension_clear_rewards(u8::MAX);
    assert_eq!(grant.cleared_level, MAX_ASCENSION);
    assert_eq!(grant.new_max_ascension, 1);
    assert_eq!(grant.shards_awarded, 150 + u32::from(MAX_ASCENSION) * 25);
    assert_eq!(profile.shards, grant.shards_awarded);

    profile.max_ascension = MAX_ASCENSION;
    let grant_max = profile.grant_ascension_clear_rewards(u8::MAX);
    assert_eq!(grant_max.cleared_level, MAX_ASCENSION);
    assert_eq!(grant_max.new_max_ascension, MAX_ASCENSION);
}

#[test]
fn save_decode_and_v1_migration_enforce_size_mmr_ascension_and_id_bounds() {
    // Oversized payload rejected before JSON parsing.
    let huge = " ".repeat(300 * 1024);
    let huge_env = SaveEnvelope {
        schema_version: SAVE_SCHEMA_VERSION_V2,
        digest: compute_envelope_digest(SAVE_SCHEMA_VERSION_V2, &huge),
        payload_json: huge,
    };
    assert!(matches!(
        decode_and_verify_meta_save(&huge_env),
        Err(MetaProgressionError::Serialization(_))
    ));

    // v2 save with forged max_ascension > MAX_ASCENSION fails closed.
    let mut bad_profile = MetaProfile::new("audit-v2");
    bad_profile.max_ascension = MAX_ASCENSION + 1;
    let bad_env = encode_meta_save(&bad_profile).expect("encode");
    assert_eq!(
        decode_and_verify_meta_save(&bad_env),
        Err(MetaProgressionError::InvalidAscensionLevel {
            level: MAX_ASCENSION + 1,
            max: MAX_ASCENSION,
        })
    );

    // v1 migration clamps extreme MMR and skips blank cosmetic IDs.
    let v1 = MetaProfileV1 {
        player_id: "legacy".to_owned(),
        shards: 100,
        mmr: -999_999,
        wins: 1,
        losses: 1,
        max_ascension: 99,
        unlocked_cosmetic_ids: vec!["   ".to_owned(), "custom-badge".to_owned()],
        wildcards: Default::default(),
    };
    let v2 = migrate_v1_to_v2(&v1);
    assert_eq!(v2.ladder.mmr, MIN_MMR);
    assert_eq!(v2.max_ascension, MAX_ASCENSION);
    assert!(v2.cosmetics.contains_key("custom-badge"));
    assert!(!v2.cosmetics.contains_key("   "));
}
