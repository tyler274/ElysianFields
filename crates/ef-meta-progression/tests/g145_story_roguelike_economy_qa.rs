#![forbid(unsafe_code)]

use ef_meta_progression::{
    MetaProfile, MetaProfileV1, MetaProgressionError, RankTier, SAVE_SCHEMA_VERSION_V1,
    SaveEnvelope, award_xp_bounded_pure, claim_unlock_tier_idempotent_pure,
    compute_envelope_digest, decode_and_verify_meta_save, encode_meta_save,
    migrate_envelope_v1_to_v2,
};
use ef_mtg_deckbuilder::WildcardBalances;

#[test]
fn v2_save_clamps_ladder_bounds_and_rejects_tampering() {
    let mut profile = MetaProfile::with_starting_shards("qa-player", 100);
    profile.ladder.tier = RankTier::Mythic;
    profile.ladder.division = 4;
    profile.ladder.pips = 99;

    let env = encode_meta_save(&profile).expect("encode");
    let decoded = decode_and_verify_meta_save(&env).expect("decode");
    assert_eq!(decoded.ladder.tier, RankTier::Mythic);
    assert_eq!(decoded.ladder.division, RankTier::HIGHEST_DIVISION);
    assert_eq!(decoded.ladder.pips, RankTier::PIPS_PER_DIVISION - 1);

    let mut tampered = env;
    tampered.payload_json.push(' ');
    assert!(matches!(
        decode_and_verify_meta_save(&tampered),
        Err(MetaProgressionError::SaveDigestMismatch { .. })
    ));
}

#[test]
fn v1_migration_drops_control_and_bidi_cosmetic_ids() {
    let v1 = MetaProfileV1 {
        player_id: "legacy".to_owned(),
        shards: 50,
        mmr: 1200,
        wins: 2,
        losses: 1,
        max_ascension: 25,
        unlocked_cosmetic_ids: vec![
            "sleeve-express-ticket".to_owned(),
            "bad\u{202E}id".to_owned(),
            "ctrl\x07id".to_owned(),
        ],
        wildcards: WildcardBalances::new(1, 0, 0, 0),
    };
    let payload_json = serde_json::to_string(&v1).expect("json");
    let env = SaveEnvelope {
        schema_version: SAVE_SCHEMA_VERSION_V1,
        digest: compute_envelope_digest(SAVE_SCHEMA_VERSION_V1, &payload_json),
        payload_json,
    };

    let migrated = migrate_envelope_v1_to_v2(&env).expect("migrate");
    let profile = decode_and_verify_meta_save(&migrated).expect("decode");
    assert_eq!(profile.max_ascension, ef_meta_progression::MAX_ASCENSION);
    assert!(profile.cosmetics["sleeve-express-ticket"].unlocked);
    assert!(!profile.cosmetics.contains_key("bad\u{202E}id"));
    assert!(!profile.cosmetics.contains_key("ctrl\x07id"));
}

#[test]
fn xp_award_and_unlock_tier_claims_are_monotonic_and_idempotent() {
    let s1 = award_xp_bounded_pure(0, u64::MAX, 500);
    assert_eq!(s1.max_level, 200);
    assert!(s1.level >= 1 && s1.level <= 200);

    let c1 = claim_unlock_tier_idempotent_pure(0, 3, 10, 5).expect("claim 1");
    assert!(c1.newly_claimed);
    let c2 = claim_unlock_tier_idempotent_pure(c1.next_mask, 3, 10, 5).expect("claim 2");
    assert!(!c2.newly_claimed);
    assert_eq!(c2.next_mask, c1.next_mask);
    assert!(claim_unlock_tier_idempotent_pure(0, 32, 10, 1).is_err());
}
