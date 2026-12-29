//! Targeted QA regression tests for the HSR story campaign Book 1-4B Spoiler
//! Firewall (including obfuscated/bidi tokens), Book 5A+ unlock, and deterministic
//! branch/showcase state digests.
#![forbid(unsafe_code)]

use ef_story_campaign_ux::{
    BOOK_5A_UNLOCK_INDEX, MAX_CHAPTERS_PER_BOOK, MAX_STORY_BOOK_INDEX, MAX_STORY_BRANCH_DEPTH,
    SPOILER_REDACTED_MARKER, SpoilerFirewallError, StoryBranchState, StoryCursor, StoryLoreEntry,
    StorySpoilerGate, filter_lore_entries_at_cursor, run_story_campaign_showcase,
    scrub_lore_line_at_cursor, text_contains_gated_name,
};

fn gated_token() -> String {
    format!("{}{}", "ni", "hilux")
}

#[test]
fn spoiler_firewall_blocks_obfuscated_and_bidi_tokens_before_book_5a() {
    let plain = gated_token();
    let leetspeak = format!("N1H{}1LUX", '\u{200b}');
    let circled = "\u{24DD}\u{24D8}\u{24D7}\u{24D8}\u{24DB}\u{24E4}\u{24E7}";
    let bidi_reversed = format!("\u{202e}{}", plain.chars().rev().collect::<String>());
    let repeated = format!("nniiihh{}iilluuxx", '\u{00ad}');

    for variant in [
        plain.as_str(),
        leetspeak.as_str(),
        circled,
        bidi_reversed.as_str(),
        repeated.as_str(),
    ] {
        assert!(
            text_contains_gated_name(variant),
            "expected obfuscated token to be detected"
        );
        let (scrubbed, redacted) = scrub_lore_line_at_cursor(BOOK_5A_UNLOCK_INDEX - 1, variant);
        assert!(redacted);
        assert_eq!(scrubbed, SPOILER_REDACTED_MARKER);
    }

    // Book 5A+ unlocks gated lore cleanly while still enforcing printable ASCII.
    let (unlocked, redacted_5a) = scrub_lore_line_at_cursor(BOOK_5A_UNLOCK_INDEX, &plain);
    assert!(!redacted_5a);
    assert!(unlocked.is_ascii());
    assert_eq!(unlocked, plain);

    let entries = vec![
        StoryLoreEntry {
            entry_id: 1,
            gate: StorySpoilerGate {
                min_book: 1,
                valid_from_chapter: 1,
            },
            text: "Astral Express departure log.".to_owned(),
        },
        StoryLoreEntry {
            entry_id: 2,
            gate: StorySpoilerGate {
                min_book: 1,
                valid_from_chapter: 1,
            },
            text: format!("Early leak: {bidi_reversed}"),
        },
        StoryLoreEntry {
            entry_id: 3,
            gate: StorySpoilerGate {
                min_book: BOOK_5A_UNLOCK_INDEX,
                valid_from_chapter: 0,
            },
            text: format!("Arc reveal: {plain}"),
        },
    ];

    // Pre-Book-5A fails closed when a visible entry contains the gated token.
    assert!(matches!(
        filter_lore_entries_at_cursor(
            StoryCursor {
                book_index: BOOK_5A_UNLOCK_INDEX - 1,
                chapter_index: 10,
            },
            &entries,
        ),
        Err(SpoilerFirewallError::GatedEntityLeakBlocked {
            entry_id: 2,
            cursor_book: 4,
        })
    ));

    // At Book 5A+, all three entries are visible without blocking.
    let visible_5a = filter_lore_entries_at_cursor(
        StoryCursor {
            book_index: BOOK_5A_UNLOCK_INDEX,
            chapter_index: 0,
        },
        &entries,
    )
    .expect("Book 5A unlocks entries");
    assert_eq!(visible_5a.len(), 3);

    // Invalid cursor bounds fail closed.
    assert!(matches!(
        filter_lore_entries_at_cursor(
            StoryCursor {
                book_index: MAX_STORY_BOOK_INDEX + 1,
                chapter_index: 0,
            },
            &[],
        ),
        Err(SpoilerFirewallError::InvalidBookIndex { .. })
    ));
    assert!(matches!(
        filter_lore_entries_at_cursor(
            StoryCursor {
                book_index: 1,
                chapter_index: MAX_CHAPTERS_PER_BOOK + 1,
            },
            &[],
        ),
        Err(SpoilerFirewallError::InvalidChapterIndex { .. })
    ));
}

#[test]
fn story_branch_state_monotonicity_depth_bounds_and_showcase_determinism() {
    assert!(matches!(
        StoryBranchState::new(MAX_STORY_BOOK_INDEX + 1, 0),
        Err(SpoilerFirewallError::InvalidBookIndex { .. })
    ));
    assert!(matches!(
        StoryBranchState::new(0, MAX_CHAPTERS_PER_BOOK + 1),
        Err(SpoilerFirewallError::InvalidChapterIndex { .. })
    ));

    let mut state = StoryBranchState::new(1, 2).expect("valid start cursor");
    state.advance_cursor(2, 1).expect("advance forward");
    assert!(matches!(
        state.advance_cursor(1, 5),
        Err(SpoilerFirewallError::CursorRegression { .. })
    ));
    assert!(matches!(
        state.advance_cursor(2, 0),
        Err(SpoilerFirewallError::CursorRegression { .. })
    ));

    assert!(matches!(
        state.record_branch_choice(100, 64),
        Err(SpoilerFirewallError::FlagOutOfRange { flag_id: 64 })
    ));
    state.record_branch_choice(100, 3).expect("first choice");
    assert!(state.has_flag(3));
    assert!(matches!(
        state.record_branch_choice(100, 4),
        Err(SpoilerFirewallError::DuplicateChoiceId { choice_id: 100 })
    ));

    for idx in 1..MAX_STORY_BRANCH_DEPTH {
        state
            .record_branch_choice(100 + idx as u32, (idx % 64) as u8)
            .expect("within branch depth ceiling");
    }
    assert!(matches!(
        state.record_branch_choice(999, 10),
        Err(SpoilerFirewallError::BranchDepthExceeded {
            max: MAX_STORY_BRANCH_DEPTH
        })
    ));

    let gate = StorySpoilerGate {
        min_book: 2,
        valid_from_chapter: 1,
    };
    assert!(state.can_unlock_content(gate, Some(3)));
    assert!(!state.can_unlock_content(gate, Some(63)));
    assert!(!state.can_unlock_content(gate, Some(99)));

    // Full five-world story campaign showcase is deterministic and pre-5A spoiler clean.
    let report_a = run_story_campaign_showcase();
    let report_b = run_story_campaign_showcase();
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.encounters_completed, 5);
    assert_eq!(report_a.boss_phase2_triggers, 5);
}
