//! Integration tests for schema-versioned save migration, append-only learned
//! design retention, crash isolation, and fail-closed checksum rejection.

use std::collections::BTreeSet;

use ef_campaign_meta::{
    LAPIDARY_SAVE_V3, LapidarySaveEnvelope, LapidarySaveV1, LapidarySaveV2, SaveMigrationError,
    load_and_verify_lapidary_envelope_json, merge_append_only_designs, migrate_v1_to_v3,
    migrate_v2_to_v3, recover_from_abrupt_exit, save_lapidary_envelope_json,
    verify_monotonic_retention,
};

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn v1_and_v2_migrations_preserve_starters_banked_shards_and_designs() {
    let v1 = LapidarySaveV1 {
        starter_deck_ids: set(&["starter.belobog", "starter.luofu"]),
        banked_gem_shards: 420,
    };
    let mut from_v1 = migrate_v1_to_v3(&v1);
    assert_eq!(from_v1.schema_version, LAPIDARY_SAVE_V3);
    assert_eq!(from_v1.starter_deck_ids, v1.starter_deck_ids);
    assert_eq!(from_v1.banked_gem_shards, 420);
    assert_eq!(from_v1.pending_raid_satchel_shards, 0);
    assert!(!from_v1.decklists_visible_default);

    merge_append_only_designs(&mut from_v1, &["gem.round_brilliant".to_owned()], 0b0011);
    let prev = from_v1.clone();
    merge_append_only_designs(&mut from_v1, &["gem.emerald_intaglio".to_owned()], 0b0100);
    assert!(verify_monotonic_retention(&prev, &from_v1).is_ok());
    assert_eq!(from_v1.learned_design_mask, 0b0111);
    assert!(matches!(
        verify_monotonic_retention(&from_v1, &prev),
        Err(SaveMigrationError::LearnedDesignShrinkBlocked { .. })
    ));

    let v2 = LapidarySaveV2 {
        starter_deck_ids: set(&["starter.penacony"]),
        banked_gem_shards: 999,
        learned_design_ids: set(&["gem.reverse_pavilion"]),
        learned_design_mask: 0b1000,
    };
    let from_v2 = migrate_v2_to_v3(&v2);
    assert_eq!(from_v2.schema_version, LAPIDARY_SAVE_V3);
    assert_eq!(from_v2.learned_design_ids, v2.learned_design_ids);
    assert_eq!(from_v2.learned_design_mask, 0b1000);
    assert_eq!(from_v2.banked_gem_shards, 999);
}

#[test]
fn crash_recovery_isolates_pending_satchel_and_envelope_fails_closed() {
    let v1 = LapidarySaveV1 {
        starter_deck_ids: set(&["starter.astral", "starter.jarilo"]),
        banked_gem_shards: 1_250,
    };
    let mut state = migrate_v1_to_v3(&v1);
    state.pending_raid_satchel_shards = 330;
    merge_append_only_designs(&mut state, &["gem.essex_crystal".to_owned()], 0b1_0000);

    let (recovered, report) = recover_from_abrupt_exit(&state);
    assert_eq!(recovered.starter_deck_ids.len(), 2);
    assert_eq!(recovered.banked_gem_shards, 1_250);
    assert_eq!(recovered.pending_raid_satchel_shards, 0);
    assert_eq!(recovered.learned_design_mask, 0b1_0000);
    assert_eq!(report.recovered_starter_decks, 2);
    assert_eq!(report.recovered_banked_shards, 1_250);
    assert_eq!(report.dropped_pending_satchel_shards, 330);
    assert_eq!(report.recovered_learned_design_count, 1);

    let json = save_lapidary_envelope_json(&recovered).expect("serialize envelope");
    let roundtrip = load_and_verify_lapidary_envelope_json(&json).expect("verify envelope");
    assert_eq!(recovered, roundtrip);

    // Tamper checksum payload -> fail closed with ChecksumMismatch.
    let mut tampered: LapidarySaveEnvelope = serde_json::from_str(&json).expect("parse envelope");
    tampered.payload.banked_gem_shards = 999_999;
    let tampered_json = serde_json::to_string(&tampered).expect("serialize tampered");
    assert!(matches!(
        load_and_verify_lapidary_envelope_json(&tampered_json),
        Err(SaveMigrationError::ChecksumMismatch { .. })
    ));

    // Tamper schema version -> fail closed with UnsupportedVersion.
    let mut wrong_ver: LapidarySaveEnvelope = serde_json::from_str(&json).expect("parse envelope");
    wrong_ver.schema_version = 99;
    let wrong_ver_json = serde_json::to_string(&wrong_ver).expect("serialize wrong version");
    assert!(matches!(
        load_and_verify_lapidary_envelope_json(&wrong_ver_json),
        Err(SaveMigrationError::UnsupportedVersion { found: 99 })
    ));
}
