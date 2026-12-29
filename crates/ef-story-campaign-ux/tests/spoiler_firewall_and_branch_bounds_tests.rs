#![forbid(unsafe_code)]
//! Integration tests for chapter-indexed `min_book` / `valid_from` spoiler
//! firewall enforcement and deterministic story branch state.

use ef_story_campaign_ux::{
    BOOK_5A_UNLOCK_INDEX, SPOILER_REDACTED_MARKER, STORY_SPOILER_KANI_HARNESS_COUNT,
    SpoilerFirewallError, StoryBranchState, StoryCursor, StoryLoreEntry, StorySpoilerGate,
    filter_lore_entries_at_cursor, scrub_lore_line_at_cursor, text_contains_gated_name,
};

#[test]
fn chapter_indexed_firewall_blocks_future_entries_and_pre_5a_obfuscated_names() {
    assert_eq!(STORY_SPOILER_KANI_HARNESS_COUNT, 2);

    let doubled = concat!("nnii", "hhiilluuxx");
    let circled = "\u{24DD}\u{24D8}\u{24D7}\u{24D8}\u{24DB}\u{24E4}\u{24E7}";
    let bidi = format!("\u{202E}{}\u{202C}", concat!("xul", "ihin"));
    for sample in [doubled, circled, &bidi] {
        assert!(text_contains_gated_name(sample));
        assert_eq!(
            scrub_lore_line_at_cursor(4, sample),
            (SPOILER_REDACTED_MARKER.to_owned(), true)
        );
    }
    assert!(!scrub_lore_line_at_cursor(BOOK_5A_UNLOCK_INDEX, "Clean Book 5A line.").1);

    let entries = vec![
        StoryLoreEntry {
            entry_id: 1,
            gate: StorySpoilerGate {
                min_book: 0,
                valid_from_chapter: 1,
            },
            text: "Aboard the Express.".to_owned(),
        },
        StoryLoreEntry {
            entry_id: 2,
            gate: StorySpoilerGate {
                min_book: 2,
                valid_from_chapter: 4,
            },
            text: "Future chapter note.".to_owned(),
        },
        StoryLoreEntry {
            entry_id: 3,
            gate: StorySpoilerGate {
                min_book: 4,
                valid_from_chapter: 1,
            },
            text: format!("Leak: {}", concat!("ni", "hilux")),
        },
    ];

    let early = filter_lore_entries_at_cursor(
        StoryCursor {
            book_index: 2,
            chapter_index: 3,
        },
        &entries,
    )
    .expect("chapter 2.3 filters safely");
    assert_eq!(early.len(), 1);
    assert_eq!(early[0].entry_id, 1);

    let leak_err = filter_lore_entries_at_cursor(
        StoryCursor {
            book_index: 4,
            chapter_index: 1,
        },
        &entries,
    );
    assert_eq!(
        leak_err,
        Err(SpoilerFirewallError::GatedEntityLeakBlocked {
            entry_id: 3,
            cursor_book: 4,
        })
    );
}

#[test]
fn deterministic_branch_state_enforces_monotonic_cursor_and_bounded_unique_choices() {
    let mut state = StoryBranchState::new(0, 1).expect("valid start");
    state.advance_cursor(1, 3).expect("forward move");
    assert_eq!(
        state.advance_cursor(1, 2),
        Err(SpoilerFirewallError::CursorRegression {
            from_book: 1,
            from_ch: 3,
            to_book: 1,
            to_ch: 2,
        })
    );
    assert_eq!(
        state.record_branch_choice(10, 64),
        Err(SpoilerFirewallError::FlagOutOfRange { flag_id: 64 })
    );
    state.record_branch_choice(10, 5).expect("choice 10");
    assert_eq!(
        state.record_branch_choice(10, 6),
        Err(SpoilerFirewallError::DuplicateChoiceId { choice_id: 10 })
    );
    assert!(state.has_flag(5));
    assert!(state.can_unlock_content(
        StorySpoilerGate {
            min_book: 1,
            valid_from_chapter: 2,
        },
        Some(5)
    ));
    assert!(!state.can_unlock_content(
        StorySpoilerGate {
            min_book: 1,
            valid_from_chapter: 2,
        },
        Some(6)
    ));
}
