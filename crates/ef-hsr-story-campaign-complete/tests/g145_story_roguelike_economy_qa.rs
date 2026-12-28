#![forbid(unsafe_code)]

use ef_hsr_story_campaign_complete::{
    sanitize_stage_caption_for_book, text_passes_stage_spoiler_firewall,
};

fn gated_token() -> String {
    concat!("ni", "hi", "lux").to_owned()
}

#[test]
fn stage_spoiler_firewall_blocks_obfuscated_and_bidi_leaks_in_books_1_to_4b() {
    let token = gated_token();
    let reversed: String = token.chars().rev().collect();
    let rtl = format!("\u{202E}{reversed}");
    let zwsp = concat!("n\u{200B}i", "\u{200D}h\u{FEFF}", "ilux");

    for book in 1..=4 {
        assert!(!text_passes_stage_spoiler_firewall(book, &token));
        assert!(!text_passes_stage_spoiler_firewall(book, &rtl));
        assert!(!text_passes_stage_spoiler_firewall(book, zwsp));
        let scrubbed = sanitize_stage_caption_for_book(book, &rtl);
        assert!(scrubbed.starts_with("[redacted"));
    }

    assert!(text_passes_stage_spoiler_firewall(5, &token));
}

#[test]
fn stage_caption_sanitizer_strips_controls_and_invisible_bidi_chars() {
    let hostile = "Herta\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2066}\u{FEFF}\x00\x07\x1b\x7f Station\tBay";
    assert_eq!(
        sanitize_stage_caption_for_book(2, hostile),
        "Herta Station\tBay"
    );
    assert_eq!(sanitize_stage_caption_for_book(5, hostile), hostile);
}
