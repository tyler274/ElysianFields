#![forbid(unsafe_code)]

use ef_meta_progression::{
    MetaProfile, MetaProfileV1, RankTier, SAVE_SCHEMA_VERSION_V1, SaveEnvelope,
    award_xp_bounded_pure, claim_unlock_tier_idempotent_pure, compute_envelope_digest,
    decode_and_verify_meta_save, encode_meta_save, migrate_envelope_v1_to_v2,
};
use ef_mtg_deckbuilder::WildcardBalances;

#[test]
fn v1_and_v2_saves_strip_control_and_bidi_from_player_id_and_cosmetics() {
    let v1 = MetaProfileV1 {
        player_id: "leg\u{202e}acy\x07\u{200b}".to_owned(),
        shards: 100,
        mmr: i32::MAX,
        wins: 1,
        losses: 0,
        max_ascension: u8::MAX,
        unlocked_cosmetic_ids: vec![
            "sleeve-express-ticket".to_owned(),
            "bad\u{202e}id".to_owned(),
            "bad\u{200b}id".to_owned(),
        ],
        wildcards: WildcardBalances::new(1, 0, 0, 0),
    };
    let payload_json = serde_json::to_string(&v1).expect("json");
    let env_v1 = SaveEnvelope {
        schema_version: SAVE_SCHEMA_VERSION_V1,
        digest: compute_envelope_digest(SAVE_SCHEMA_VERSION_V1, &payload_json),
        payload_json,
    };

    let migrated = migrate_envelope_v1_to_v2(&env_v1).expect("migrate");
    let profile = decode_and_verify_meta_save(&migrated).expect("decode");
    assert_eq!(profile.player_id, "legacy");
    assert!(!profile.cosmetics.contains_key("bad\u{202e}id"));
    assert!(!profile.cosmetics.contains_key("bad\u{200b}id"));

    let mut v2 = MetaProfile::with_starting_shards("qa\u{202e}\x1bplayer", 50);
    v2.ladder.tier = RankTier::Mythic;
    v2.ladder.division = 99;
    v2.ladder.pips = 99;
    let env_v2 = encode_meta_save(&v2).expect("encode");
    let decoded_v2 = decode_and_verify_meta_save(&env_v2).expect("decode v2");
    assert_eq!(decoded_v2.player_id, "qaplayer");
    assert_eq!(decoded_v2.ladder.division, RankTier::HIGHEST_DIVISION);
    assert_eq!(decoded_v2.ladder.pips, RankTier::PIPS_PER_DIVISION - 1);
}

#[test]
fn xp_and_unlock_claims_stay_bounded_and_idempotent() {
    let xp = award_xp_bounded_pure(u64::MAX, u64::MAX, u16::MAX);
    assert!(xp.level >= 1 && xp.level <= xp.max_level);

    let first = claim_unlock_tier_idempotent_pure(0, 1, 5, 5).expect("first claim");
    assert!(first.newly_claimed);
    let second = claim_unlock_tier_idempotent_pure(first.next_mask, 1, 5, 5).expect("second");
    assert!(!second.newly_claimed);
    assert_eq!(second.next_mask, first.next_mask);
}
