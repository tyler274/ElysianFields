//! G143.31 QA suite for `ef-campaign-meta`:
//! - Checksummed campaign save round-trip, wrong schema, malformed JSON, and tamper rejection
//! - Lapidary v1/v2 -> v3 save migration, append-only design retention, and starter vault protection
//! - Crash isolation dropping only pending raid-satchel shards while preserving starters & banked stash
//! - Early-arc Spoiler Firewall verification across canonical campaign chapters

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_campaign_meta::{
    CAMPAIGN_SAVE_SCHEMA_VERSION, CampaignMetaError, CampaignState, LAPIDARY_SAVE_V3,
    LapidarySaveEnvelope, LapidarySaveV1, LapidarySaveV2, SaveMigrationError,
    canonical_campaign_chapters, load_and_verify_campaign_json,
    load_and_verify_lapidary_envelope_json, merge_append_only_designs, migrate_v1_to_v3,
    migrate_v2_to_v3, recover_from_abrupt_exit, recover_stash_on_crash, save_campaign_json,
    save_lapidary_envelope_json, verify_campaign_spoiler_firewall, verify_monotonic_retention,
};

#[test]
fn campaign_save_rejects_malformed_json_bad_schema_and_checksum_tamper() {
    let state = CampaignState::default();
    let json = save_campaign_json(&state).expect("serialize campaign save");
    let loaded = load_and_verify_campaign_json(&json).expect("verify campaign save");
    assert_eq!(loaded, state);

    assert!(matches!(
        load_and_verify_campaign_json("{not valid json"),
        Err(CampaignMetaError::Serialization(_))
    ));

    let mut bad_schema = json.replace(
        &format!("\"schema_version\": \"{CAMPAIGN_SAVE_SCHEMA_VERSION}\""),
        "\"schema_version\": \"9.9\"",
    );
    assert_ne!(bad_schema, json);
    assert!(matches!(
        load_and_verify_campaign_json(&bad_schema),
        Err(CampaignMetaError::UnsupportedSaveSchema { .. })
    ));

    // Tamper payload without updating checksum -> ChecksumMismatch.
    bad_schema = json.replace(
        "\"total_stage3d_acts_unlocked\": 0",
        "\"total_stage3d_acts_unlocked\": 99",
    );
    assert_ne!(bad_schema, json);
    assert!(matches!(
        load_and_verify_campaign_json(&bad_schema),
        Err(CampaignMetaError::ChecksumMismatch { .. })
    ));
}

#[test]
fn lapidary_save_migration_preserves_starters_designs_and_isolates_crashes() {
    let v1 = LapidarySaveV1 {
        starter_deck_ids: BTreeSet::from(["starter-astral".to_owned()]),
        banked_gem_shards: 250,
    };
    let mut from_v1 = migrate_v1_to_v3(&v1);
    assert_eq!(from_v1.schema_version, LAPIDARY_SAVE_V3);
    assert_eq!(from_v1.starter_deck_ids, v1.starter_deck_ids);
    assert_eq!(from_v1.banked_gem_shards, 250);
    assert_eq!(from_v1.pending_raid_satchel_shards, 0);
    assert!(!from_v1.decklists_visible_default);

    let v2 = LapidarySaveV2 {
        starter_deck_ids: BTreeSet::from([
            "starter-astral".to_owned(),
            "starter-belobog".to_owned(),
        ]),
        banked_gem_shards: 400,
        learned_design_ids: BTreeSet::from(["cut-brilliant".to_owned()]),
        learned_design_mask: 0b0011,
    };
    let mut from_v2 = migrate_v2_to_v3(&v2);
    merge_append_only_designs(&mut from_v2, &["cut-princess".to_owned()], 0b0100);
    assert_eq!(from_v2.learned_design_mask, 0b0111);
    assert_eq!(from_v2.learned_design_ids.len(), 2);

    // Monotonic retention blocks shrinking starter decks or learned designs.
    let mut shrunk_starters = from_v2.clone();
    shrunk_starters.starter_deck_ids.remove("starter-belobog");
    assert!(matches!(
        verify_monotonic_retention(&from_v2, &shrunk_starters),
        Err(SaveMigrationError::LearnedDesignShrinkBlocked { .. })
    ));

    let mut shrunk_designs = from_v2.clone();
    shrunk_designs.learned_design_ids.remove("cut-princess");
    assert!(matches!(
        verify_monotonic_retention(&from_v2, &shrunk_designs),
        Err(SaveMigrationError::LearnedDesignShrinkBlocked { .. })
    ));

    // Crash recovery drops pending satchel loot while keeping all starters, banked shards, and designs.
    from_v2.pending_raid_satchel_shards = 1_500;
    let (s, b, p) = recover_stash_on_crash(2, 400, 1_500);
    assert_eq!((s, b, p), (2, 400, 0));
    let (recovered_v2, crash_report) = recover_from_abrupt_exit(&from_v2);
    assert_eq!(crash_report.recovered_starter_decks, 2);
    assert_eq!(crash_report.recovered_banked_shards, 400);
    assert_eq!(crash_report.dropped_pending_satchel_shards, 1_500);
    assert_eq!(crash_report.recovered_learned_design_count, 2);
    assert_eq!(crash_report.recovered_learned_mask, 0b0111);
    assert_eq!(recovered_v2.pending_raid_satchel_shards, 0);

    // Envelope checksum & version checks reject tampering cleanly.
    let env_json = save_lapidary_envelope_json(&recovered_v2).expect("serialize envelope");
    let verified = load_and_verify_lapidary_envelope_json(&env_json).expect("verify envelope");
    assert_eq!(verified, recovered_v2);

    let mut env: LapidarySaveEnvelope = serde_json::from_str(&env_json).expect("parse envelope");
    env.payload.banked_gem_shards = 999_999;
    let tampered = serde_json::to_string(&env).expect("re-serialize tampered");
    assert!(matches!(
        load_and_verify_lapidary_envelope_json(&tampered),
        Err(SaveMigrationError::ChecksumMismatch { .. })
    ));

    env.schema_version = 99;
    let bad_ver = serde_json::to_string(&env).expect("re-serialize bad ver");
    assert!(matches!(
        load_and_verify_lapidary_envelope_json(&bad_ver),
        Err(SaveMigrationError::UnsupportedVersion { found: 99 })
    ));

    from_v1.pending_raid_satchel_shards = 10;
    let (recovered_v1, _) = recover_from_abrupt_exit(&from_v1);
    assert_eq!(recovered_v1.banked_gem_shards, 250);
    assert_eq!(recovered_v1.pending_raid_satchel_shards, 0);
}

#[test]
fn canonical_campaign_chapters_pass_spoiler_firewall() {
    let chapters = canonical_campaign_chapters();
    assert_eq!(verify_campaign_spoiler_firewall(&chapters), Ok(()));
}
