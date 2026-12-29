#![forbid(unsafe_code)]

use ef_story_campaign_ux::{
    BOOK_5A_UNLOCK_INDEX, MAX_CHAPTERS_PER_BOOK, MAX_STORY_BOOK_INDEX, MAX_STORY_BRANCH_DEPTH,
    SPOILER_REDACTED_MARKER, SpoilerFirewallError, StoryBranchState, StoryCursor, StoryLoreEntry,
    StorySpoilerGate, filter_lore_entries_at_cursor, run_story_campaign_showcase,
    scrub_lore_line_at_cursor, text_contains_gated_name,
};

#[test]
fn g143_spoiler_firewall_confusables_bidi_and_book_5a_unlock() {
    let plain = concat!("Nihi", "lux");
    assert!(text_contains_gated_name(plain));
    assert!(text_contains_gated_name("N\u{200B}ih\u{200D}ilux"));
    assert!(text_contains_gated_name(&format!(
        "\u{202E}{}\u{202C}",
        plain.chars().rev().collect::<String>()
    )));
    assert!(!text_contains_gated_name("Astral Express"));

    let (scrubbed, hit) = scrub_lore_line_at_cursor(BOOK_5A_UNLOCK_INDEX - 1, plain);
    assert!(hit);
    assert_eq!(scrubbed, SPOILER_REDACTED_MARKER);

    let entries = vec![
        StoryLoreEntry {
            entry_id: 1,
            gate: StorySpoilerGate {
                min_book: 1,
                valid_from_chapter: 1,
            },
            text: "Safe Belobog archive".to_owned(),
        },
        StoryLoreEntry {
            entry_id: 2,
            gate: StorySpoilerGate {
                min_book: 2,
                valid_from_chapter: 1,
            },
            text: plain.to_owned(),
        },
    ];
    let ok_vis = filter_lore_entries_at_cursor(
        StoryCursor {
            book_index: 1,
            chapter_index: 1,
        },
        &entries,
    )
    .expect("book 1 safe");
    assert_eq!(ok_vis.len(), 1);
    assert_eq!(
        filter_lore_entries_at_cursor(
            StoryCursor {
                book_index: 2,
                chapter_index: 1,
            },
            &entries,
        ),
        Err(SpoilerFirewallError::GatedEntityLeakBlocked {
            entry_id: 2,
            cursor_book: 2,
        })
    );
    let post_5a = filter_lore_entries_at_cursor(
        StoryCursor {
            book_index: BOOK_5A_UNLOCK_INDEX,
            chapter_index: 1,
        },
        &entries,
    )
    .expect("book 5a unlocked");
    assert_eq!(post_5a.len(), 2);
}

#[test]
fn g143_branch_state_monotonic_flags_depth_cap_and_showcase() {
    assert_eq!(
        StoryBranchState::new(MAX_STORY_BOOK_INDEX + 1, 0),
        Err(SpoilerFirewallError::InvalidBookIndex {
            book_index: MAX_STORY_BOOK_INDEX + 1,
        })
    );
    assert_eq!(
        StoryBranchState::new(0, MAX_CHAPTERS_PER_BOOK + 1),
        Err(SpoilerFirewallError::InvalidChapterIndex {
            chapter_index: MAX_CHAPTERS_PER_BOOK + 1,
        })
    );

    let mut state = StoryBranchState::new(1, 3).expect("valid state");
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
        state.record_branch_choice(1, 64),
        Err(SpoilerFirewallError::FlagOutOfRange { flag_id: 64 })
    );
    state.record_branch_choice(10, 2).expect("choice 10");
    assert_eq!(
        state.record_branch_choice(10, 3),
        Err(SpoilerFirewallError::DuplicateChoiceId { choice_id: 10 })
    );
    assert!(state.has_flag(2));
    assert!(!state.can_unlock_content(
        StorySpoilerGate {
            min_book: 2,
            valid_from_chapter: 1,
        },
        Some(2)
    ));
    state.advance_cursor(2, 1).expect("advance to 2.1");
    assert!(state.can_unlock_content(
        StorySpoilerGate {
            min_book: 2,
            valid_from_chapter: 1,
        },
        Some(2)
    ));

    for i in 1..MAX_STORY_BRANCH_DEPTH {
        state
            .record_branch_choice(100 + i as u32, (i % 64) as u8)
            .expect("within depth");
    }
    assert_eq!(
        state.record_branch_choice(999, 0),
        Err(SpoilerFirewallError::BranchDepthExceeded {
            max: MAX_STORY_BRANCH_DEPTH,
        })
    );

    let rep1 = run_story_campaign_showcase();
    let rep2 = run_story_campaign_showcase();
    assert_eq!(rep1, rep2);
    assert_eq!(rep1.encounters_completed, 5);
}
