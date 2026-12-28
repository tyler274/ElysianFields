//! Regression tests for the `ef-campaign-meta` hardening audit.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_campaign_meta::{
    LAPIDARY_SAVE_V3, LapidarySaveV3, SaveMigrationError, chapter_contains_gated_spoiler,
    load_and_verify_lapidary_envelope_json, save_lapidary_envelope_json,
    verify_monotonic_retention,
};

#[test]
fn verify_monotonic_retention_rejects_same_length_design_id_replacement() {
    let mut prev_ids = BTreeSet::new();
    prev_ids.insert("design_alpha".to_owned());
    prev_ids.insert("design_beta".to_owned());
    let prev = LapidarySaveV3 {
        schema_version: LAPIDARY_SAVE_V3,
        starter_deck_ids: BTreeSet::from(["starter_1".to_owned()]),
        banked_gem_shards: 100,
        pending_raid_satchel_shards: 0,
        learned_design_ids: prev_ids,
        learned_design_mask: 0b0011,
        decklists_visible_default: false,
    };

    // Replacing design_beta with design_gamma keeps len == 2 and mask == 0b0011,
    // so subset validation must fail closed.
    let mut swapped_ids = BTreeSet::new();
    swapped_ids.insert("design_alpha".to_owned());
    swapped_ids.insert("design_gamma".to_owned());
    let swapped = LapidarySaveV3 {
        learned_design_ids: swapped_ids,
        ..prev.clone()
    };
    assert!(matches!(
        verify_monotonic_retention(&prev, &swapped),
        Err(SaveMigrationError::LearnedDesignShrinkBlocked { .. })
    ));

    // Strict superset passes cleanly.
    let mut grown = prev.clone();
    grown.learned_design_ids.insert("design_gamma".to_owned());
    grown.learned_design_mask |= 0b0100;
    assert!(verify_monotonic_retention(&prev, &grown).is_ok());
}

#[test]
fn lapidary_envelope_rejects_tampered_checksum_and_wrong_version() {
    let save = LapidarySaveV3 {
        schema_version: LAPIDARY_SAVE_V3,
        starter_deck_ids: BTreeSet::from(["starter_1".to_owned()]),
        banked_gem_shards: 500,
        pending_raid_satchel_shards: 25,
        learned_design_ids: BTreeSet::from(["design_alpha".to_owned()]),
        learned_design_mask: 1,
        decklists_visible_default: false,
    };
    let json = save_lapidary_envelope_json(&save).expect("serialize save envelope");
    let loaded = load_and_verify_lapidary_envelope_json(&json).expect("verify intact save");
    assert_eq!(loaded, save);

    let tampered = json.replace("500", "999");
    assert!(matches!(
        load_and_verify_lapidary_envelope_json(&tampered),
        Err(SaveMigrationError::ChecksumMismatch { .. })
    ));

    let wrong_ver = json.replace("\"schema_version\": 3", "\"schema_version\": 2");
    assert!(matches!(
        load_and_verify_lapidary_envelope_json(&wrong_ver),
        Err(SaveMigrationError::UnsupportedVersion { .. })
    ));
}

#[test]
fn spoiler_firewall_catches_rle_reversed_gated_token_in_books_1_to_4b() {
    let reversed_payload = format!("\u{202B}{}", ["xu", "lih", "in"].concat());
    assert!(chapter_contains_gated_spoiler(&reversed_payload, 0));
    assert!(chapter_contains_gated_spoiler(&reversed_payload, 4));
    assert!(!chapter_contains_gated_spoiler(&reversed_payload, 5));
}
