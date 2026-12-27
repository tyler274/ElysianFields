//! Integration tests for canonical Unicode confusable spoiler normalization SSOT.

use ef_game_core::{
    SPOILER_BOOK_5A_INDEX, SPOILER_SCRUB_MARKER, contains_gated_spoiler, fold_confusable_ascii,
    is_book_spoiler_gated, normalize_spoiler_scan_key, scrub_gated_spoiler,
};

#[test]
fn folds_fullwidth_cyrillic_greek_latin_diacritics_and_leetspeak() {
    // Fullwidth uppercase and lowercase ASCII.
    assert_eq!(fold_confusable_ascii('\u{FF2E}'), Some('n'));
    assert_eq!(fold_confusable_ascii('\u{FF49}'), Some('i'));
    assert_eq!(fold_confusable_ascii('\u{FF58}'), Some('x'));

    // Cyrillic homoglyphs.
    assert_eq!(fold_confusable_ascii('\u{0430}'), Some('a'));
    assert_eq!(fold_confusable_ascii('\u{0435}'), Some('e'));
    assert_eq!(fold_confusable_ascii('\u{0456}'), Some('i'));
    assert_eq!(fold_confusable_ascii('\u{043E}'), Some('o'));
    assert_eq!(fold_confusable_ascii('\u{0445}'), Some('x'));
    assert_eq!(fold_confusable_ascii('\u{04BB}'), Some('h'));
    assert_eq!(fold_confusable_ascii('\u{04CF}'), Some('l'));
    assert_eq!(fold_confusable_ascii('\u{043F}'), Some('n'));
    assert_eq!(fold_confusable_ascii('\u{0438}'), Some('u'));

    // Greek homoglyphs.
    assert_eq!(fold_confusable_ascii('\u{03B1}'), Some('a'));
    assert_eq!(fold_confusable_ascii('\u{03B9}'), Some('i'));
    assert_eq!(fold_confusable_ascii('\u{03BD}'), Some('n'));
    assert_eq!(fold_confusable_ascii('\u{03C5}'), Some('u'));
    assert_eq!(fold_confusable_ascii('\u{03C7}'), Some('x'));
    assert_eq!(fold_confusable_ascii('\u{03B7}'), Some('h'));

    // Latin extended / diacritics.
    assert_eq!(fold_confusable_ascii('\u{0131}'), Some('i'));
    assert_eq!(fold_confusable_ascii('\u{00F1}'), Some('n'));
    assert_eq!(fold_confusable_ascii('\u{00ED}'), Some('i'));
    assert_eq!(fold_confusable_ascii('\u{00FC}'), Some('u'));
    assert_eq!(fold_confusable_ascii('\u{0142}'), Some('l'));

    // Leetspeak digits.
    assert_eq!(fold_confusable_ascii('1'), Some('i'));
    assert_eq!(fold_confusable_ascii('0'), Some('o'));
    assert_eq!(fold_confusable_ascii('3'), Some('e'));
    assert_eq!(fold_confusable_ascii('4'), Some('a'));
    assert_eq!(fold_confusable_ascii('5'), Some('s'));
    assert_eq!(fold_confusable_ascii('7'), Some('t'));

    // Zero-width formatters, combining marks, and separators dropped.
    assert_eq!(fold_confusable_ascii('\u{200B}'), None);
    assert_eq!(fold_confusable_ascii('\u{2060}'), None);
    assert_eq!(fold_confusable_ascii('\u{FEFF}'), None);
    assert_eq!(fold_confusable_ascii('\u{0301}'), None);
    assert_eq!(fold_confusable_ascii('-'), None);
    assert_eq!(fold_confusable_ascii(' '), None);
}

#[test]
fn detects_and_scrubs_obfuscated_spoilers_strictly_before_book_5a() {
    let expected = concat!("ni", "hilux");
    let samples = [
        concat!("ni", "hilux").to_owned(),
        "n\u{200B}i\u{2060}h\u{FEFF}i-l_u.x".to_owned(),
        "\u{FF2E}\u{FF49}\u{FF48}\u{FF49}\u{FF4C}\u{FF55}\u{FF58}".to_owned(),
        "\u{043F}\u{0456}\u{04BB}\u{0456}\u{04CF}\u{0438}\u{0445}".to_owned(),
        "\u{03BD}\u{03B9}\u{03B7}\u{03B9}l\u{03C5}\u{03C7}".to_owned(),
        "\u{00F1}\u{00ED}\u{0301}h\u{0131}\u{0142}\u{00FC}x".to_owned(),
        "n1h1lux".to_owned(),
        "nnn-iii-hhh-iii-lll-uuu-xxx".to_owned(),
    ];

    assert_eq!(normalize_spoiler_scan_key(&samples[1]), expected);
    assert_eq!(normalize_spoiler_scan_key(&samples[2]), expected);
    assert_eq!(normalize_spoiler_scan_key(&samples[3]), expected);
    assert_eq!(normalize_spoiler_scan_key(&samples[4]), expected);
    assert_eq!(normalize_spoiler_scan_key(&samples[5]), expected);
    assert_eq!(normalize_spoiler_scan_key(&samples[6]), expected);

    for book_idx in 0..SPOILER_BOOK_5A_INDEX {
        assert!(is_book_spoiler_gated(book_idx));
        for sample in &samples {
            assert!(contains_gated_spoiler(sample, book_idx));
            let (scrubbed, changed) = scrub_gated_spoiler(sample, book_idx);
            assert!(changed);
            assert_eq!(scrubbed, SPOILER_SCRUB_MARKER);
        }
        assert!(!contains_gated_spoiler(
            "Astral Express truce offer",
            book_idx
        ));
    }

    // Book 5A+ unlocks gated names.
    for book_idx in SPOILER_BOOK_5A_INDEX..=8 {
        assert!(!is_book_spoiler_gated(book_idx));
        for sample in &samples {
            assert!(!contains_gated_spoiler(sample, book_idx));
            let (kept, changed) = scrub_gated_spoiler(sample, book_idx);
            assert!(!changed);
            assert_eq!(&kept, sample);
        }
    }
}
