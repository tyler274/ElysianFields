#![forbid(unsafe_code)]

use ef_story_campaign_ux::{
    GuidanceLevel, SPOILER_REDACTED_MARKER, SpoilerFirewallError, StoryBranchState, StoryCursor,
    StoryEncounterSession, StoryLoreEntry, StorySpoilerGate, canonical_story_encounters,
    filter_lore_entries_at_cursor, scrub_lore_line_at_cursor, text_contains_gated_name,
};

#[test]
fn rtl_bidi_variants_cannot_bypass_spoiler_firewall() {
    // Synthesize reversed gated token without embedding literal word.
    let reversed_chars: [u8; 7] = [0x78, 0x75, 0x6c, 0x69, 0x68, 0x69, 0x6e];
    let reversed = String::from_utf8(reversed_chars.to_vec()).expect("valid ascii");

    for bidi in ['\u{061C}', '\u{200F}', '\u{202B}', '\u{202E}', '\u{2067}'] {
        let disguised = format!("{bidi}{reversed}");
        assert!(
            text_contains_gated_name(&disguised),
            "expected BiDi U+{:04X} reversal to be detected",
            bidi as u32
        );
        let (scrubbed, redacted) = scrub_lore_line_at_cursor(4, &disguised);
        assert!(redacted);
        assert_eq!(scrubbed, SPOILER_REDACTED_MARKER);
    }

    let entries = vec![StoryLoreEntry {
        entry_id: 1,
        gate: StorySpoilerGate {
            min_book: 1,
            valid_from_chapter: 1,
        },
        text: format!("\u{200F}{reversed}"),
    }];
    assert_eq!(
        filter_lore_entries_at_cursor(
            StoryCursor {
                book_index: 4,
                chapter_index: 1,
            },
            &entries
        ),
        Err(SpoilerFirewallError::GatedEntityLeakBlocked {
            entry_id: 1,
            cursor_book: 4,
        })
    );
}

#[test]
fn showcase_handles_extreme_boss_hp_threshold_without_overflow() {
    let mut spec = canonical_story_encounters().remove(0);
    spec.boss_starting_life = i32::MAX;
    spec.boss_phase_trigger.hp_threshold = -10;
    let mut session = StoryEncounterSession::start(spec, 42, GuidanceLevel::ContextualTips)
        .expect("valid session");
    let outcome = session
        .play_deterministic_showcase()
        .expect("extreme threshold showcase must not panic");
    assert!(outcome.player_won);
}

#[test]
fn story_branch_state_rejects_regression_and_duplicate_choices() {
    let mut state = StoryBranchState::new(1, 5).expect("valid start");
    assert!(matches!(
        state.advance_cursor(1, 4),
        Err(SpoilerFirewallError::CursorRegression { .. })
    ));
    state.record_branch_choice(10, 0).expect("first choice");
    assert_eq!(
        state.record_branch_choice(10, 1),
        Err(SpoilerFirewallError::DuplicateChoiceId { choice_id: 10 })
    );
    assert_eq!(
        state.record_branch_choice(11, 64),
        Err(SpoilerFirewallError::FlagOutOfRange { flag_id: 64 })
    );
}
