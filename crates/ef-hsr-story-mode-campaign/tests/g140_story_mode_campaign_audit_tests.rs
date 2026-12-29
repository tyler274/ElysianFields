//! Regression tests from the ef-hsr-story-mode-campaign deep audit.

#![forbid(unsafe_code)]

use ef_hsr_story_mode_campaign::{
    CAMPAIGN_CLEAR_VALID_MASK, CampaignError, CampaignSaveState, MAX_CAMPAIGN_SAVE_BYTES,
};
use serde_json::Value;

#[test]
fn merge_and_import_mask_reserved_high_bits_and_bound_payload_size() {
    let state = CampaignSaveState::new_default("audit-player").expect("valid default save");
    let profile_with_high_bits = r#"{
        "player_id": "audit-player",
        "campaign_clear_bitset": 4294967295,
        "unlocked_decks": [],
        "unlocked_cosmetics": [],
        "revision": 1,
        "checksum_fnv1a64": 0
    }"#;

    let merged = state
        .merge_into_save_profile_json(profile_with_high_bits)
        .expect("merge should succeed");
    let parsed: Value = serde_json::from_str(&merged).expect("valid merged json");
    let merged_bits = parsed["campaign_clear_bitset"]
        .as_u64()
        .expect("bitset field");
    assert_eq!(merged_bits & !u64::from(CAMPAIGN_CLEAR_VALID_MASK), 0);

    let imported = CampaignSaveState::import_from_save_profile_json(profile_with_high_bits)
        .expect("import should succeed");
    assert_eq!(
        imported.campaign_clear_bitset & !CAMPAIGN_CLEAR_VALID_MASK,
        0
    );

    let oversized = " ".repeat(MAX_CAMPAIGN_SAVE_BYTES + 1);
    assert!(matches!(
        state.merge_into_save_profile_json(&oversized),
        Err(CampaignError::InvalidSave(_))
    ));
    assert!(matches!(
        CampaignSaveState::import_from_save_profile_json(&oversized),
        Err(CampaignError::InvalidSave(_))
    ));
}

#[test]
fn merge_and_import_ignore_u32_overflowing_bitset() {
    let state = CampaignSaveState::new_default("audit-player").expect("valid default save");
    let overflowing_profile = r#"{
        "player_id": "audit-player",
        "campaign_clear_bitset": 4294967297,
        "unlocked_decks": [],
        "unlocked_cosmetics": [],
        "revision": 1,
        "checksum_fnv1a64": 0
    }"#;
    let merged = state
        .merge_into_save_profile_json(overflowing_profile)
        .expect("merge should succeed");
    let parsed: Value = serde_json::from_str(&merged).expect("valid json");
    assert_eq!(parsed["campaign_clear_bitset"].as_u64(), Some(0));

    let imported = CampaignSaveState::import_from_save_profile_json(overflowing_profile)
        .expect("import should succeed");
    assert_eq!(imported.campaign_clear_bitset, 0);
}
