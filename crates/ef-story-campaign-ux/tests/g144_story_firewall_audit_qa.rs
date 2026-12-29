#![forbid(unsafe_code)]

//! G144 QA verifying Book 1-4B Spoiler Firewall catches invisible Mongolian vowel
//! separators (`\u{180E}`) and math format characters (`\u{2060}..=\u{2065}`),
//! while unlocking cleanly at Book 5A.

use ef_story_campaign_ux::spoiler_firewall_and_branch_bounds::{
    BOOK_5A_UNLOCK_INDEX, SPOILER_REDACTED_MARKER, scrub_lore_line_at_cursor,
    text_contains_gated_name,
};

#[test]
fn spoiler_firewall_blocks_invisible_format_chars_before_book_5a() {
    let part_a = concat!("Ni", "hi");
    let part_b = "lux";
    for sep in [
        "\u{180E}", "\u{2060}", "\u{2061}", "\u{2062}", "\u{2063}", "\u{2064}", "\u{2065}",
    ] {
        let disguised = format!("Whispered {part_a}{sep}{part_b} omen");
        assert!(
            text_contains_gated_name(&disguised),
            "firewall missed separator {sep:?}"
        );
        let (scrubbed, blocked) = scrub_lore_line_at_cursor(BOOK_5A_UNLOCK_INDEX - 1, &disguised);
        assert!(blocked);
        assert!(scrubbed.contains(SPOILER_REDACTED_MARKER));
        assert!(!text_contains_gated_name(&scrubbed));
    }

    let plain = format!("Whispered {part_a}{part_b} omen");
    let (post_reveal, blocked_post) = scrub_lore_line_at_cursor(BOOK_5A_UNLOCK_INDEX, &plain);
    assert!(!blocked_post);
    assert_eq!(post_reveal, plain);
}
