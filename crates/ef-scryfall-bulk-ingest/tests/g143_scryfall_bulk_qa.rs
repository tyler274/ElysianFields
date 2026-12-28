#![forbid(unsafe_code)]

use ef_scryfall_bulk_ingest::{
    MAX_SCRYFALL_CHUNK_SIZE, MIN_SCRYFALL_CHUNK_SIZE, ScryfallBoundsError,
    ScryfallIngestAccounting, ascii_display_text, clamp_scryfall_chunk_size_pure,
    ingest_scryfall_json, showcase_scryfall_bulk_ingest, showcase_scryfall_bulk_ingest_json,
    slice_scryfall_cursor_checked_pure, slice_scryfall_cursor_clamped_pure,
    validate_ingest_stats_conservation,
};

#[test]
fn g143_scryfall_chunk_cursor_overflow_and_accounting_bounds() {
    assert_eq!(clamp_scryfall_chunk_size_pure(0), MIN_SCRYFALL_CHUNK_SIZE);
    assert_eq!(
        clamp_scryfall_chunk_size_pure(usize::MAX),
        MAX_SCRYFALL_CHUNK_SIZE
    );

    let clamped = slice_scryfall_cursor_clamped_pure(100, 90, 50);
    assert!(clamped.is_within_bounds());
    assert_eq!((clamped.offset, clamped.len), (90, 10));
    assert_eq!(clamped.end_offset(), 100);

    assert_eq!(
        slice_scryfall_cursor_checked_pure(100, usize::MAX, 1),
        Err(ScryfallBoundsError::CursorOutOfBounds)
    );
    assert_eq!(
        slice_scryfall_cursor_checked_pure(100, 95, 6),
        Err(ScryfallBoundsError::CursorOutOfBounds)
    );

    let ok_acct = ScryfallIngestAccounting {
        accepted: 70,
        skipped: 20,
        rejected: 10,
        total: 100,
    };
    assert!(ok_acct.is_conserved());
    assert_eq!(ok_acct.validate_conservation_pure(), Ok(100));

    let bad_acct = ScryfallIngestAccounting {
        accepted: 70,
        skipped: 20,
        rejected: 11,
        total: 100,
    };
    assert!(!bad_acct.is_conserved());
    assert!(matches!(
        bad_acct.validate_conservation_pure(),
        Err(ScryfallBoundsError::ConservationMismatch { .. })
    ));
}

#[test]
fn g143_scryfall_ingest_sanitization_conservation_and_showcase() {
    let raw_text = "Legend \u{2014} \u{201C}Alpha\u{201D}";
    let clean = ascii_display_text(raw_text);
    assert!(clean.is_ascii());

    let sample = r#"[
      {
        "id": "00000000-0000-0000-0000-000000000001",
        "name": "Sol Ring",
        "mana_cost": "{1}",
        "cmc": 1.0,
        "type_line": "Artifact",
        "oracle_text": "{T}: Add {C}{C}.",
        "colors": [],
        "color_identity": [],
        "set": "cmm",
        "collector_number": "410",
        "rarity": "uncommon",
        "layout": "normal",
        "legalities": { "commander": "legal" }
      }
    ]"#;
    let res = ingest_scryfall_json(sample).expect("ingest valid sample");
    assert_eq!(res.records.len(), 1);
    assert!(validate_ingest_stats_conservation(&res.stats).is_ok());

    assert!(ingest_scryfall_json("{not valid json").is_err());

    let s1 = showcase_scryfall_bulk_ingest();
    let s2 = showcase_scryfall_bulk_ingest();
    assert_eq!(s1, s2);
    let json = showcase_scryfall_bulk_ingest_json();
    assert!(json.is_ascii());
    assert!(!json.is_empty());
}
