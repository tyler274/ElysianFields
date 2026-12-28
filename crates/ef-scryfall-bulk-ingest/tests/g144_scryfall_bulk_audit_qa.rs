#![forbid(unsafe_code)]

use ef_scryfall_bulk_ingest::{
    MAX_SCRYFALL_CHUNK_SIZE, MIN_SCRYFALL_CHUNK_SIZE, ScryfallBoundsError,
    ScryfallIngestAccounting, ascii_display_text, clamp_scryfall_chunk_size_pure, fold_card_name,
    ingest_scryfall_json, slice_scryfall_cursor_checked_pure,
};

#[test]
fn ascii_display_text_and_fold_card_name_strip_controls_and_bidi() {
    let cleaned = ascii_display_text("Sol\x00\x1b Ring");
    assert!(!cleaned.bytes().any(|b| b.is_ascii_control()));
    assert!(cleaned.is_ascii());

    let folded_clean = fold_card_name("Sol Ring");
    let folded_obfuscated = fold_card_name("Sol\u{200B}\u{202E}\u{00AD}\x00 Ring");
    assert_eq!(folded_clean, folded_obfuscated);
    assert_eq!(folded_clean, "sol ring");
}

#[test]
fn bulk_ingest_cursor_conservation_and_dedupe_hold() {
    assert_eq!(clamp_scryfall_chunk_size_pure(0), MIN_SCRYFALL_CHUNK_SIZE);
    assert_eq!(
        clamp_scryfall_chunk_size_pure(usize::MAX),
        MAX_SCRYFALL_CHUNK_SIZE
    );
    assert_eq!(
        slice_scryfall_cursor_checked_pure(10, usize::MAX, 1),
        Err(ScryfallBoundsError::CursorOutOfBounds)
    );

    let acct = ScryfallIngestAccounting {
        accepted: 5,
        skipped: 2,
        rejected: 1,
        total: 8,
    };
    assert!(acct.is_conserved());

    let json = r#"[
        {"name": "Sol Ring", "layout": "normal", "type_line": "Artifact", "cmc": 1},
        {"name": "Sol\u200b Ring", "layout": "normal", "type_line": "Artifact", "cmc": 1, "oracle_text": "Tap: Add {C}{C}."}
    ]"#;
    let res = ingest_scryfall_json(json).expect("ingest succeeds");
    assert_eq!(res.stats.ingested_cards, 1);
    assert_eq!(res.stats.skipped_duplicates, 1);
}
