#![forbid(unsafe_code)]

use ef_replay_match_theater::{
    REPLAY_BOOK_5A_INDEX, REPLAY_BOOKMARK_SPOILER_MARKER, clamp_scrub_index,
    scrub_replay_bookmark_label, should_expose_replay_hidden_zone,
};

#[test]
fn replay_bookmark_scrubber_catches_rtl_bidi_mark_and_invisible_obfuscation() {
    let word = concat!("ni", "hilux");
    let rev: String = word.chars().rev().collect();

    for bidi in ['\u{061C}', '\u{200F}', '\u{202B}', '\u{202E}', '\u{2067}'] {
        let hostile = format!("{bidi}{rev}");
        let (out, hit) = scrub_replay_bookmark_label(&hostile, REPLAY_BOOK_5A_INDEX - 1);
        assert!(hit, "expected scrub for U+{:04X}", bidi as u32);
        assert_eq!(out, REPLAY_BOOKMARK_SPOILER_MARKER);
    }

    let invisible = "ni\u{180E}hi\u{2061}\u{2062}\u{2063}\u{2064}\u{2065}lux";
    let (out_inv, hit_inv) = scrub_replay_bookmark_label(invisible, REPLAY_BOOK_5A_INDEX - 1);
    assert!(hit_inv);
    assert_eq!(out_inv, REPLAY_BOOKMARK_SPOILER_MARKER);
}

#[test]
fn scrub_index_and_hidden_zone_exposure_enforce_strict_bounds() {
    assert_eq!(clamp_scrub_index(99, 0, 0), None);
    assert_eq!(clamp_scrub_index(99, 0, 10), Some(9));
    assert_eq!(clamp_scrub_index(-99, 5, 10), Some(0));
    assert!(should_expose_replay_hidden_zone(1, Some(1)));
    assert!(!should_expose_replay_hidden_zone(1, Some(2)));
    assert!(!should_expose_replay_hidden_zone(1, None));
}
