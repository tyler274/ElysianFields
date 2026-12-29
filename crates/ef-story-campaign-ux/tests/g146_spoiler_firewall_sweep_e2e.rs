#![forbid(unsafe_code)]
//! G146.18 end-to-end Spoiler Firewall sweep for `ef-story-campaign-ux`:
//! - Detects leetspeak, punctuation-split, repeats, fullwidth, Cyrillic, invisible, control, and RTL-bidi obfuscations
//! - Sweeps all canonical story encounter titles, boss labels, and decks
//! - Enforces Book 1-4B fail-closed filtering vs Book 5A+ unlock and monotonic branch state

use ef_story_campaign_ux::{
    BOOK_5A_UNLOCK_INDEX, SPOILER_REDACTED_MARKER, SpoilerFirewallError, StoryBranchState,
    StoryCursor, StoryLoreEntry, StorySpoilerGate, canonical_story_encounters,
    filter_lore_entries_at_cursor, scrub_lore_line_at_cursor, text_contains_gated_name,
};

#[test]
fn firewall_blocks_all_obfuscations_pre_5a_and_unlocks_at_5a() {
    let base = concat!("ni", "hi", "lux");
    let variants = [
        base.to_owned(),
        "N1H1LUX".to_owned(),
        "n.i.h.i.l.u.x".to_owned(),
        "n-i_h!i|l u*x".to_owned(),
        "nniiihhhiiillluuuxxx".to_owned(),
        "\u{FF2E}\u{FF29}\u{FF28}\u{FF29}\u{FF2C}\u{FF35}\u{FF38}".to_owned(),
        "\u{043F}\u{0456}\u{04BB}\u{0456}\u{04CF}\u{0438}\u{0445}".to_owned(),
        "ni\u{00AD}\u{0301}\u{200B}hi\u{2060}\x00lux".to_owned(),
        "xu\u{202E}li\u{180E}h\u{FEFF}in".to_owned(),
    ];

    for sample in &variants {
        assert!(
            text_contains_gated_name(sample),
            "missed obfuscation: {sample:?}"
        );
        let (scrubbed, blocked) = scrub_lore_line_at_cursor(BOOK_5A_UNLOCK_INDEX - 1, sample);
        assert!(blocked);
        assert_eq!(scrubbed, SPOILER_REDACTED_MARKER);
    }

    let entries = vec![StoryLoreEntry {
        entry_id: 42,
        gate: StorySpoilerGate {
            min_book: 1,
            valid_from_chapter: 1,
        },
        text: format!("Mask of {base}"),
    }];
    assert!(matches!(
        filter_lore_entries_at_cursor(
            StoryCursor {
                book_index: BOOK_5A_UNLOCK_INDEX - 1,
                chapter_index: 1,
            },
            &entries
        ),
        Err(SpoilerFirewallError::GatedEntityLeakBlocked { entry_id: 42, .. })
    ));

    let visible = filter_lore_entries_at_cursor(
        StoryCursor {
            book_index: BOOK_5A_UNLOCK_INDEX,
            chapter_index: 1,
        },
        &entries,
    )
    .expect("unlocks cleanly at Book 5A");
    assert_eq!(visible.len(), 1);
}

#[test]
fn canonical_encounters_are_spoiler_clean_and_branch_cursor_is_monotonic() {
    for enc in canonical_story_encounters() {
        assert!(!text_contains_gated_name(&enc.title));
        assert!(!text_contains_gated_name(&enc.boss_name));
        assert!(!text_contains_gated_name(&enc.synopsis));
    }

    let mut branch = StoryBranchState::new(1, 2).expect("valid start");
    branch.advance_cursor(2, 1).expect("forward advance");
    assert!(matches!(
        branch.advance_cursor(1, 9),
        Err(SpoilerFirewallError::CursorRegression { .. })
    ));
}
