//! G144.27 QA audit suite for `ef-hsr-story-mode-campaign`:
//! - `player_id` length ceiling and ASCII/Unicode control-character rejections
//! - Save-state schema version, reserved bitset, and FNV-1a checksum verification
//! - Monotonic chapter unlock, late-arc alias firewall bounds, and reward claim guards
//! - Clean default campaign text lint and deterministic session digest

#![forbid(unsafe_code)]

use ef_design_workbench::SpoilerPolicy;
use ef_hsr_story_mode_campaign::save_state::MAX_PLAYER_ID_BYTES;
use ef_hsr_story_mode_campaign::{
    CAMPAIGN_CLEAR_VALID_MASK, CAMPAIGN_SAVE_SCHEMA_V1, CampaignError, CampaignSaveState,
    ChapterBoundsError, ChapterFirewallEntry, ChapterRewardClaimState, LATE_ARC_ALIAS_MIN_BOOK,
    MAX_BOOK_INDEX, MAX_CHAPTER_REWARD_CREDITS, PlanetaryChapterId, StoryCampaignSession,
    chapter_is_unlocked_pure, filter_visible_entries_for_book, is_content_visible_for_book_pure,
    is_late_arc_alias_allowed_pure, try_claim_chapter_reward_pure, try_mark_chapter_cleared_pure,
};

#[test]
fn save_state_rejects_empty_oversized_and_control_char_player_ids() {
    let exact_limit = "p".repeat(MAX_PLAYER_ID_BYTES);
    let ok = CampaignSaveState::new_default(&exact_limit).expect("exact limit accepted");
    ok.verify().expect("exact limit verifies");

    let over_limit = "p".repeat(MAX_PLAYER_ID_BYTES + 1);
    assert!(matches!(
        CampaignSaveState::new_default(&over_limit),
        Err(CampaignError::InvalidSave(_))
    ));

    for bad_id in [
        "",
        "   ",
        "pilot\n",
        "pilot\r\n",
        "pilot\0null",
        "pilot\ttab",
        "pilot\x1besc",
        "pilot\u{0085}nel",
    ] {
        assert!(
            matches!(
                CampaignSaveState::new_default(bad_id),
                Err(CampaignError::InvalidSave(_))
            ),
            "expected InvalidSave for player_id={bad_id:?}"
        );
    }

    // Crafted JSON carrying a control char or oversize player_id must fail verify() on import.
    let mut tampered = CampaignSaveState::new_default("valid-pilot").expect("valid save");
    tampered.player_id = "pilot\nspoof".to_owned();
    let _ = tampered.reseal().expect("reseal succeeds structurally");
    let raw = serde_json::to_string(&tampered).expect("encode json");
    assert!(matches!(
        CampaignSaveState::from_json_verified(&raw),
        Err(CampaignError::InvalidSave(_))
    ));

    let profile_bad = r#"{
        "player_id": "pilot\rspoof",
        "campaign_clear_bitset": 0,
        "unlocked_decks": [],
        "unlocked_cosmetics": [],
        "revision": 1,
        "checksum_fnv1a64": 0
    }"#;
    assert!(matches!(
        CampaignSaveState::import_from_save_profile_json(profile_bad),
        Err(CampaignError::InvalidSave(_))
    ));
}

#[test]
fn save_state_enforces_schema_reserved_bits_and_checksum_integrity() {
    let mut state = CampaignSaveState::new_default("trailblazer-g144").expect("valid save");
    state.mark_chapter_cleared(PlanetaryChapterId::HertaSpaceStation);
    let _ = state.reseal().expect("reseal ok");
    let pretty = state.to_json_pretty().expect("pretty json");
    let roundtrip = CampaignSaveState::from_json_verified(&pretty).expect("roundtrip ok");
    assert_eq!(roundtrip, state);

    let mut bad_schema = state.clone();
    bad_schema.schema_version = CAMPAIGN_SAVE_SCHEMA_V1 + 1;
    let _ = bad_schema.reseal().expect("reseal ok");
    assert!(matches!(
        bad_schema.verify(),
        Err(CampaignError::InvalidSave(_))
    ));

    let mut high_bit = state.clone();
    high_bit.campaign_clear_bitset |= !CAMPAIGN_CLEAR_VALID_MASK;
    let _ = high_bit.reseal().expect("reseal ok");
    assert!(matches!(
        high_bit.verify(),
        Err(CampaignError::InvalidSave(_))
    ));

    let mut corrupt = state;
    corrupt.cosmic_fragments = 999;
    assert!(matches!(
        corrupt.verify(),
        Err(CampaignError::ChecksumMismatch { .. })
    ));
}

#[test]
fn chapter_unlock_firewall_bounds_and_reward_claims_fail_closed() {
    assert!(chapter_is_unlocked_pure(0, 0));
    assert!(!chapter_is_unlocked_pure(0, 1));
    assert!(!chapter_is_unlocked_pure(!CAMPAIGN_CLEAR_VALID_MASK, 0));
    assert!(matches!(
        try_mark_chapter_cleared_pure(0, 1),
        Err(ChapterBoundsError::ChapterLocked { chapter_idx: 1 })
    ));
    assert!(matches!(
        try_mark_chapter_cleared_pure(0, 99),
        Err(ChapterBoundsError::InvalidChapterIndex {
            chapter_idx: 99,
            ..
        })
    ));
    assert!(matches!(
        try_mark_chapter_cleared_pure(1_u32 << 10, 0),
        Err(ChapterBoundsError::InvalidBitset { .. })
    ));

    let mut ledger = ChapterRewardClaimState::new();
    ledger.mark_cleared(0).expect("clear ch0");
    assert!(ledger.invariants_hold());
    assert_eq!(ledger.claim_reward(0, 500).expect("first claim"), 500);
    assert!(matches!(
        ledger.claim_reward(0, 500),
        Err(ChapterBoundsError::RewardAlreadyClaimed { chapter_idx: 0 })
    ));
    assert!(matches!(
        ledger.claim_reward(1, 500),
        Err(ChapterBoundsError::ChapterNotCleared { chapter_idx: 1 })
    ));
    assert!(matches!(
        ledger.claim_reward(0, MAX_CHAPTER_REWARD_CREDITS + 1),
        Err(ChapterBoundsError::RewardExceedsCap { .. })
    ));
    assert!(matches!(
        try_claim_chapter_reward_pure(1, 0, 0, 1, u64::MAX),
        Err(ChapterBoundsError::CreditOverflow)
    ));

    assert!(is_content_visible_for_book_pure(1, 1));
    assert!(!is_content_visible_for_book_pure(2, 1));
    assert!(!is_content_visible_for_book_pure(1, MAX_BOOK_INDEX + 1));
    assert!(!is_late_arc_alias_allowed_pure(LATE_ARC_ALIAS_MIN_BOOK - 1));
    assert!(is_late_arc_alias_allowed_pure(LATE_ARC_ALIAS_MIN_BOOK));
    assert!(!is_late_arc_alias_allowed_pure(MAX_BOOK_INDEX + 1));

    let entries = vec![
        ChapterFirewallEntry {
            entry_id: "belobog-intro".to_owned(),
            min_book: 1,
            requires_late_arc_alias: false,
            summary: "Arrival on Jarilo-VI.".to_owned(),
        },
        ChapterFirewallEntry {
            entry_id: "late-alias-dossier".to_owned(),
            min_book: 5,
            requires_late_arc_alias: true,
            summary: "Sealed archive entry.".to_owned(),
        },
    ];
    assert_eq!(filter_visible_entries_for_book(&entries, 4).len(), 1);
    assert_eq!(filter_visible_entries_for_book(&entries, 5).len(), 1);
    assert_eq!(filter_visible_entries_for_book(&entries, 6).len(), 2);
}

#[test]
fn campaign_session_lint_and_digest_are_clean_and_deterministic() {
    let s1 = StoryCampaignSession::new("lint-pilot").expect("session 1");
    let s2 = StoryCampaignSession::new("lint-pilot").expect("session 2");
    assert_eq!(s1.determinism_digest(), s2.determinism_digest());

    let policy = SpoilerPolicy::default();
    let findings = s1.lint_campaign_text(&policy);
    assert!(findings.is_empty(), "unexpected findings: {findings:?}");
}
