//! G146.79 E2E tests for `ef-scryfall-bulk-ingest`.
//!
//! Covers control/invisible/bidi stripping in card-name folding and ASCII
//! display text, chunk clamping, cursor overflow guards, and dedup accounting.

#![forbid(unsafe_code)]

use ef_scryfall_bulk_ingest::{
    MAX_SCRYFALL_CHUNK_SIZE, MIN_SCRYFALL_CHUNK_SIZE, ScryfallBoundsError,
    ScryfallIngestAccounting, ascii_display_text, clamp_scryfall_chunk_size_pure, fold_card_name,
    ingest_scryfall_json, slice_scryfall_cursor_checked_pure,
};

#[test]
fn scryfall_ingest_sanitization_bounds_and_dedup_hold() {
    let display = ascii_display_text("Arcane\u{202E}\u{200B}\x00\x1b Signet");
    assert!(display.is_ascii());
    assert!(!display.bytes().any(|b| b.is_ascii_control()));
    assert_eq!(
        fold_card_name("Arcane\u{202E}\u{200B}\u{00AD}\x00 Signet"),
        "arcane signet"
    );

    assert_eq!(clamp_scryfall_chunk_size_pure(0), MIN_SCRYFALL_CHUNK_SIZE);
    assert_eq!(
        clamp_scryfall_chunk_size_pure(usize::MAX),
        MAX_SCRYFALL_CHUNK_SIZE
    );
    assert_eq!(
        slice_scryfall_cursor_checked_pure(5, usize::MAX, 1),
        Err(ScryfallBoundsError::CursorOutOfBounds)
    );
    assert!(
        ScryfallIngestAccounting {
            accepted: 3,
            skipped: 1,
            rejected: 0,
            total: 4,
        }
        .is_conserved()
    );

    let json = r#"[
        {"name": "Arcane Signet", "layout": "normal", "type_line": "Artifact", "cmc": 2},
        {"name": "Arcane\u202e\u200b Signet", "layout": "normal", "type_line": "Artifact", "cmc": 2}
    ]"#;
    let res = ingest_scryfall_json(json).expect("ingest");
    assert_eq!(res.stats.ingested_cards, 1);
    assert_eq!(res.stats.skipped_duplicates, 1);
}
