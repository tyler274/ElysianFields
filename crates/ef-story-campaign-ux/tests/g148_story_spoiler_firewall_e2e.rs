#![forbid(unsafe_code)]
//! E2E tests for story chapter progression and strict Book 1-4B Spoiler Firewall enforcement.

use ef_story_campaign_ux::{
    BOOK_5A_UNLOCK_INDEX, SPOILER_REDACTED_MARKER, SpoilerFirewallError, StoryBranchState,
    StoryCursor, StoryLoreEntry, StorySpoilerGate, filter_lore_entries_at_cursor,
    run_story_campaign_showcase, scrub_lore_line_at_cursor, text_contains_gated_name,
};

#[test]
fn story_campaign_showcase_completes_all_five_worlds_deterministically() {
    let report_a = run_story_campaign_showcase();
    let report_b = run_story_campaign_showcase();
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.encounters_completed, 5);
    assert_eq!(report_a.worlds_covered.len(), 5);
    assert_eq!(report_a.boss_phase2_triggers, 5);
    assert!(report_a.total_xp_awarded > 0);
    assert!(report_a.total_cards_unlocked > 0);
}

#[test]
fn book_1_to_4b_spoiler_firewall_blocks_gated_names_and_confusables_fail_closed() {
    let gated = ["Ni", "hi", "lux"].concat();
    let leetspeak = ["N1", "h1", "lux"].concat();
    let bidi_rev = format!("\u{202E}{}", gated.chars().rev().collect::<String>());

    assert!(text_contains_gated_name(&gated));
    assert!(text_contains_gated_name(&leetspeak));
    assert!(text_contains_gated_name(&bidi_rev));
    assert!(!text_contains_gated_name("Astral Express Data Bank"));

    let entries = vec![
        StoryLoreEntry {
            entry_id: 1,
            gate: StorySpoilerGate {
                min_book: 1,
                valid_from_chapter: 1,
            },
            text: "Safe Belobog archive entry.".to_owned(),
        },
        StoryLoreEntry {
            entry_id: 2,
            gate: StorySpoilerGate {
                min_book: 2,
                valid_from_chapter: 3,
            },
            text: format!("Early leak mentioning {gated}."),
        },
        StoryLoreEntry {
            entry_id: 3,
            gate: StorySpoilerGate {
                min_book: BOOK_5A_UNLOCK_INDEX,
                valid_from_chapter: 1,
            },
            text: format!("Unlocked Book 5A reference to {gated}."),
        },
    ];

    // Book 1 Ch 1 sees only entry 1.
    let vis_b1 = filter_lore_entries_at_cursor(
        StoryCursor {
            book_index: 1,
            chapter_index: 1,
        },
        &entries,
    )
    .expect("book 1 safe");
    assert_eq!(vis_b1.len(), 1);
    assert_eq!(vis_b1[0].entry_id, 1);

    // Book 4 Ch 10 exposes entry 2 -> fail-closed leak block!
    let err = filter_lore_entries_at_cursor(
        StoryCursor {
            book_index: 4,
            chapter_index: 10,
        },
        &entries,
    )
    .expect_err("book 4 leak must be blocked");
    assert_eq!(
        err,
        SpoilerFirewallError::GatedEntityLeakBlocked {
            entry_id: 2,
            cursor_book: 4,
        }
    );

    // Scrubbing pre-Book-5A lines replaces gated names with pure-ASCII marker.
    let (scrubbed, redacted) = scrub_lore_line_at_cursor(4, &format!("Whisper of {leetspeak}"));
    assert!(redacted);
    assert_eq!(scrubbed, SPOILER_REDACTED_MARKER);

    let (allowed, redacted_5a) =
        scrub_lore_line_at_cursor(BOOK_5A_UNLOCK_INDEX, &format!("Revealed {gated}"));
    assert!(!redacted_5a);
    assert!(allowed.contains(&gated));

    // Monotonic story branch cursor refuses regression.
    let mut branch = StoryBranchState::new(1, 1).expect("init branch");
    branch.advance_cursor(2, 4).expect("advance forward");
    let reg_err = branch
        .advance_cursor(2, 3)
        .expect_err("regression must fail");
    assert_eq!(
        reg_err,
        SpoilerFirewallError::CursorRegression {
            from_book: 2,
            from_ch: 4,
            to_book: 2,
            to_ch: 3,
        }
    );
}
