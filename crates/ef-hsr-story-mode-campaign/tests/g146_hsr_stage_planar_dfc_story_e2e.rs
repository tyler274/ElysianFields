//! G146.51 E2E tests for `ef-hsr-story-mode-campaign`.
//!
//! Covers save-state integrity, deterministic progression and replay resets,
//! chapter unlock monotonicity, reward claim idempotency, and late-arc alias
//! gating across books.

#![forbid(unsafe_code)]

use ef_design_workbench::SpoilerPolicy;
use ef_hsr_story_mode_campaign::{
    CampaignError, CampaignSaveState, ChapterBoundsError, ChapterRewardClaimState,
    LATE_ARC_ALIAS_MIN_BOOK, MAX_BOOK_INDEX, PlanetaryChapterId, StoryCampaignSession,
    chapter_is_unlocked_pure, is_content_visible_for_book_pure, is_late_arc_alias_allowed_pure,
    try_mark_chapter_cleared_pure,
};

#[test]
fn save_roundtrip_unlock_monotonicity_and_firewall_bounds_hold() {
    let mut save = CampaignSaveState::new_default("e2e-trailblazer").expect("new save");
    save.mark_chapter_cleared(PlanetaryChapterId::HertaSpaceStation);
    let _ = save.reseal().expect("reseal save");
    let json = save.to_json_pretty().expect("serialize save");
    let loaded = CampaignSaveState::from_json_verified(&json).expect("reload save");
    assert_eq!(save, loaded);

    let mut tampered = loaded;
    tampered.cosmic_fragments = tampered.cosmic_fragments.saturating_add(1);
    assert!(matches!(
        tampered.verify(),
        Err(CampaignError::ChecksumMismatch { .. })
    ));

    assert!(chapter_is_unlocked_pure(0, 0));
    assert!(!chapter_is_unlocked_pure(0, 1));
    assert!(matches!(
        try_mark_chapter_cleared_pure(0, 1),
        Err(ChapterBoundsError::ChapterLocked { chapter_idx: 1 })
    ));

    let mut ledger = ChapterRewardClaimState::new();
    ledger.mark_cleared(0).expect("clear ch0");
    assert_eq!(ledger.claim_reward(0, 250), Ok(250));
    assert!(matches!(
        ledger.claim_reward(0, 250),
        Err(ChapterBoundsError::RewardAlreadyClaimed { chapter_idx: 0 })
    ));
    assert!(ledger.invariants_hold());

    assert!(!is_content_visible_for_book_pure(5, 4));
    assert!(is_content_visible_for_book_pure(4, 4));
    assert!(!is_late_arc_alias_allowed_pure(LATE_ARC_ALIAS_MIN_BOOK - 1));
    assert!(is_late_arc_alias_allowed_pure(LATE_ARC_ALIAS_MIN_BOOK));
    assert!(!is_late_arc_alias_allowed_pure(MAX_BOOK_INDEX + 1));

    let s1 = StoryCampaignSession::new("det-pilot").expect("s1");
    let s2 = StoryCampaignSession::new("det-pilot").expect("s2");
    assert_eq!(s1.determinism_digest(), s2.determinism_digest());
    assert!(s1.lint_campaign_text(&SpoilerPolicy::default()).is_empty());
}
