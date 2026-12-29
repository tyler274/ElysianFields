//! Integration tests for monotonic chapter unlock ordering, book-indexed spoiler
//! firewall gating, and idempotent bounded chapter reward claims.

use ef_hsr_story_mode_campaign::{
    ChapterBoundsError, ChapterFirewallEntry, ChapterRewardClaimState, LATE_ARC_ALIAS_MIN_BOOK,
    MAX_BOOK_INDEX, MAX_CHAPTER_REWARD_CREDITS, chapter_is_unlocked_pure,
    filter_visible_entries_for_book, is_content_visible_for_book_pure,
    is_late_arc_alias_allowed_pure,
};

#[test]
fn chapter_unlock_and_reward_claim_are_monotonic_and_idempotent() {
    let mut state = ChapterRewardClaimState::new();
    assert!(chapter_is_unlocked_pure(state.clear_bitset, 0));
    assert!(!chapter_is_unlocked_pure(state.clear_bitset, 1));
    assert!(!chapter_is_unlocked_pure(state.clear_bitset, 6));

    // Skipping prerequisite chapter 0 fails closed.
    assert_eq!(
        state.mark_cleared(1),
        Err(ChapterBoundsError::ChapterLocked { chapter_idx: 1 })
    );
    // Claiming uncleared chapter fails closed.
    assert_eq!(
        state.claim_reward(0, 500),
        Err(ChapterBoundsError::ChapterNotCleared { chapter_idx: 0 })
    );

    // Clear chapter 0, then unlock chapter 1.
    assert!(state.mark_cleared(0).is_ok());
    assert!(chapter_is_unlocked_pure(state.clear_bitset, 1));
    assert_eq!(
        state.claim_reward(0, MAX_CHAPTER_REWARD_CREDITS + 1),
        Err(ChapterBoundsError::RewardExceedsCap {
            reward: MAX_CHAPTER_REWARD_CREDITS + 1,
            max: MAX_CHAPTER_REWARD_CREDITS
        })
    );
    assert_eq!(state.claim_reward(0, 1_200), Ok(1_200));
    // Duplicate claim fails closed without double-crediting.
    assert_eq!(
        state.claim_reward(0, 1_200),
        Err(ChapterBoundsError::RewardAlreadyClaimed { chapter_idx: 0 })
    );
    assert_eq!(state.total_credits, 1_200);
    assert!(state.invariants_hold());

    // Sequential clear of chapter 1 succeeds.
    assert!(state.mark_cleared(1).is_ok());
    assert_eq!(state.claim_reward(1, 2_000), Ok(3_200));
    assert!(state.invariants_hold());
}

#[test]
fn spoiler_firewall_blocks_future_books_and_pre_late_arc_entries() {
    assert!(is_content_visible_for_book_pure(1, 1));
    assert!(!is_content_visible_for_book_pure(4, 3));
    assert!(!is_content_visible_for_book_pure(1, MAX_BOOK_INDEX + 1));

    for book in 0..LATE_ARC_ALIAS_MIN_BOOK {
        assert!(!is_late_arc_alias_allowed_pure(book));
    }
    assert!(is_late_arc_alias_allowed_pure(LATE_ARC_ALIAS_MIN_BOOK));
    assert!(is_late_arc_alias_allowed_pure(MAX_BOOK_INDEX));
    assert!(!is_late_arc_alias_allowed_pure(MAX_BOOK_INDEX + 1));

    let entries = vec![
        ChapterFirewallEntry {
            entry_id: "hss-intro".to_owned(),
            min_book: 1,
            requires_late_arc_alias: false,
            summary: "Station arrival briefing.".to_owned(),
        },
        ChapterFirewallEntry {
            entry_id: "penacony-codex".to_owned(),
            min_book: 4,
            requires_late_arc_alias: false,
            summary: "Dreamscape chronicle.".to_owned(),
        },
        ChapterFirewallEntry {
            entry_id: "late-arc-dossier".to_owned(),
            min_book: LATE_ARC_ALIAS_MIN_BOOK,
            requires_late_arc_alias: true,
            summary: "Restricted late-arc identity entry.".to_owned(),
        },
    ];

    let book_2: Vec<&str> = filter_visible_entries_for_book(&entries, 2)
        .into_iter()
        .map(|e| e.entry_id.as_str())
        .collect();
    assert_eq!(book_2, vec!["hss-intro"]);

    let book_5: Vec<&str> = filter_visible_entries_for_book(&entries, 5)
        .into_iter()
        .map(|e| e.entry_id.as_str())
        .collect();
    assert_eq!(book_5, vec!["hss-intro", "penacony-codex"]);

    let book_6: Vec<&str> = filter_visible_entries_for_book(&entries, 6)
        .into_iter()
        .map(|e| e.entry_id.as_str())
        .collect();
    assert_eq!(
        book_6,
        vec!["hss-intro", "penacony-codex", "late-arc-dossier"]
    );
}
