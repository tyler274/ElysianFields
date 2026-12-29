#![forbid(unsafe_code)]

use ef_replay_match_theater::{
    REPLAY_BOOK_5A_INDEX, REPLAY_BOOKMARK_SPOILER_MARKER, ReplayAuthoritativeSeat,
    project_replay_seat, resolve_seek_index, scrub_replay_bookmark_label,
};

#[test]
fn bookmark_scrubber_blocks_invisible_format_and_bidi_chars_before_book_5a() {
    let base = concat!("ni", "hilux");
    let payloads = [
        concat!(
            "n\u{180E}i",
            "\u{2061}h\u{2062}i\u{2063}l\u{2064}u\u{2065}x"
        )
        .to_string(),
        format!("\u{202E}{}\u{2066}", base.chars().rev().collect::<String>()),
        format!("\u{00AD}{}\u{FEFF}", base),
    ];
    for raw in payloads {
        let (clean, redacted) = scrub_replay_bookmark_label(&raw, REPLAY_BOOK_5A_INDEX - 1);
        assert!(redacted, "expected spoiler redaction for {raw:?}");
        assert_eq!(clean, REPLAY_BOOKMARK_SPOILER_MARKER);
        assert!(clean.is_ascii());
    }
    let (ctrl_clean, ctrl_redacted) = scrub_replay_bookmark_label("Turn\0 4\x07 Push\n", 1);
    assert!(!ctrl_redacted);
    assert!(ctrl_clean.is_ascii());
    assert!(!ctrl_clean.chars().any(|c| c.is_ascii_control()));
}

#[test]
fn replay_fow_redacts_hidden_zones_and_seek_index_fails_closed() {
    let seat = ReplayAuthoritativeSeat {
        seat: 2,
        public_cards: vec!["PUBLIC_CMDR_2".to_string()],
        hand_cards: vec!["SECRET_HAND_2".to_string()],
        library_order: vec!["SECRET_LIB_2".to_string()],
        face_down_cards: vec!["SECRET_MORPH_2".to_string()],
        private_decklist: vec!["SECRET_DECK_2".to_string()],
    };
    let proj = project_replay_seat(&seat, Some(0), false);
    assert!(proj.hand_cards.is_empty());
    assert_eq!(proj.library_count, 1);
    assert!(proj.face_down_cards.is_empty());
    assert!(proj.private_decklist.is_empty());
    assert_eq!(resolve_seek_index(0, 0), None);
    assert_eq!(resolve_seek_index(5, 5), None);
    assert_eq!(resolve_seek_index(4, 5), Some(4));
}
