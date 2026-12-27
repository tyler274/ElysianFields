//! Integration tests for Story-to-Commander tactics coaching and gem advice.

use ef_tutorial_campaign_coach::{
    CommanderTacticDomain, ENCOUNTER_FLAG_ANTE_ENABLED, ENCOUNTER_FLAG_UNSLOTTED_GEM_SOCKET,
    ENCOUNTER_FLAG_USING_STARTER_DECK, MAX_HINT_PRIORITY_BPS, MAX_STORY_BOOK_INDEX,
    STORY_BOOK_5A_INDEX, StoryEncounterContext, TACTICS_SPOILER_MARKER, clamp_story_book_index,
    compute_hint_priority_bps, generate_commander_tactics_report, is_story_book_spoiler_gated,
};

fn sample_context(book_index: u8, note: &str) -> StoryEncounterContext {
    StoryEncounterContext {
        book_index,
        encounter_id: "belobog_ch03_boss".to_string(),
        turn_number: 4,
        opponent_mana_open: 3,
        stack_depth: 1,
        flags: ENCOUNTER_FLAG_UNSLOTTED_GEM_SOCKET
            | ENCOUNTER_FLAG_ANTE_ENABLED
            | ENCOUNTER_FLAG_USING_STARTER_DECK,
        narrative_note: note.to_string(),
    }
}

#[test]
fn prioritizes_all_five_domains_with_bounded_scores_and_deterministic_digest() {
    let ctx = sample_context(1, "Cocolia holds interaction open");
    let r1 = generate_commander_tactics_report(&ctx);
    let r2 = generate_commander_tactics_report(&ctx);
    assert_eq!(r1, r2);
    assert_eq!(r1.tips.len(), 5);
    assert!(r1.safe_narrative_note.is_ascii());
    assert!(!r1.spoiler_redacted);

    for tip in &r1.tips {
        assert!(tip.priority_bps <= MAX_HINT_PRIORITY_BPS);
        assert!(tip.title.is_ascii());
        assert!(tip.action_summary.is_ascii());
        assert!(tip.commander_transfer.is_ascii());
    }

    // Both StackInterruptHold (5500+3500+1000) and AnteStarterDeckSafety (6000+3500+1000 clamped)
    // hit the 10_000 bps cap; tie-breaker orders by CommanderTacticDomain enum declaration order.
    assert_eq!(r1.tips[0].domain, CommanderTacticDomain::StackInterruptHold);
    assert_eq!(r1.tips[0].priority_bps, MAX_HINT_PRIORITY_BPS);
    assert_eq!(
        r1.tips[1].domain,
        CommanderTacticDomain::AnteStarterDeckSafety
    );
    assert_eq!(r1.tips[1].priority_bps, MAX_HINT_PRIORITY_BPS);
}

#[test]
fn enforces_book_5a_spoiler_gate_including_unicode_homoglyphs() {
    let gated = concat!("ni", "hilux");
    let cyrillic = concat!("n", "\u{0456}", "h", "\u{0456}", "lux");
    let fullwidth = concat!("\u{FF4E}", "ihilux");
    let zwsp = concat!("n\u{200B}i\u{0301}", "h\u{200B}ilux");

    for payload in [gated, cyrillic, fullwidth, zwsp] {
        let rep4 = generate_commander_tactics_report(&sample_context(4, payload));
        assert!(rep4.spoiler_redacted, "Book 4 must block payload");
        assert_eq!(rep4.safe_narrative_note, TACTICS_SPOILER_MARKER);
        assert!(rep4.safe_narrative_note.is_ascii());
    }

    let rep5 = generate_commander_tactics_report(&sample_context(STORY_BOOK_5A_INDEX, gated));
    assert!(!rep5.spoiler_redacted);
    assert!(rep5.safe_narrative_note.contains(gated));
}

#[test]
fn exhaustive_spot_check_for_clamping_and_priority_bounds() {
    for raw in 0u8..=255 {
        let clamped = clamp_story_book_index(raw);
        assert!(clamped <= MAX_STORY_BOOK_INDEX);
        assert_eq!(
            is_story_book_spoiler_gated(clamped),
            clamped < STORY_BOOK_5A_INDEX
        );
    }

    for domain_raw in 0u8..5 {
        let domain = CommanderTacticDomain::from_u8_mod(domain_raw);
        for u in [0u16, 1_000, 10_000, u16::MAX] {
            for b in [0u16, 500, u16::MAX] {
                assert!(compute_hint_priority_bps(domain, u, b) <= MAX_HINT_PRIORITY_BPS);
            }
        }
    }
}
