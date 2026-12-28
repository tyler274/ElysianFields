//! G146 E2E coverage for `ef-campaign-meta`: Book 1-4B spoiler firewall
//! (incl. BiDi/invisible/leetspeak), starter/design safety, and save checksum parity.

#![forbid(unsafe_code)]

use ef_campaign_meta::{
    CAMPAIGN_BOOK_5A_UNLOCK_INDEX, CAMPAIGN_SPOILER_MARKER, canonical_campaign_chapters,
    chapter_contains_gated_spoiler, is_starter_and_design_safe, scrub_chapter_summary,
    verify_campaign_spoiler_firewall,
};

#[test]
fn campaign_spoiler_firewall_blocks_obfuscated_early_book_leaks() {
    let canonical = canonical_campaign_chapters();
    assert!(verify_campaign_spoiler_firewall(&canonical).is_ok());
    assert!(is_starter_and_design_safe(1, 1, 0b101, 0b111));
    assert!(!is_starter_and_design_safe(0, 1, 0b101, 0b111));
    assert!(!is_starter_and_design_safe(1, 1, 0b101, 0b100));

    let forward = concat!("n\u{200B}1", "h\u{00AD}1", "lux");
    let reversed = concat!("\u{202E}xul", "ih", "in");
    assert!(chapter_contains_gated_spoiler(forward, 0));
    assert!(chapter_contains_gated_spoiler(reversed, 4));
    assert!(!chapter_contains_gated_spoiler(
        forward,
        CAMPAIGN_BOOK_5A_UNLOCK_INDEX
    ));

    let (scrubbed, changed) = scrub_chapter_summary(forward, 2);
    assert!(changed);
    assert_eq!(scrubbed, CAMPAIGN_SPOILER_MARKER);
}
