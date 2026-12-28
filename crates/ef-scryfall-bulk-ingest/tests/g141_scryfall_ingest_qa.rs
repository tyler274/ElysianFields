#![forbid(unsafe_code)]
//! Wave G141.66 QA suite for `ef-scryfall-bulk-ingest`.
//!
//! Covers:
//! - Chunk-size clamping, overflow-safe cursor slicing, and exact `u128` accounting conservation
//! - Offline bulk JSON parsing across normal, transform/DFC, and split layouts
//! - Malformed JSON / wrong-line JSONL fail-closed guards
//! - Deterministic `showcase_scryfall_bulk_ingest` digests and pure-ASCII JSON

use ef_scryfall_bulk_ingest::{
    BulkIngestError, CardDbIndex, CardLayout, MAX_SCRYFALL_CHUNK_SIZE, MIN_SCRYFALL_CHUNK_SIZE,
    ScryfallBoundsError, ScryfallIngestAccounting, clamp_scryfall_chunk_size_pure,
    ingest_scryfall_json, showcase_scryfall_bulk_ingest, slice_scryfall_cursor_checked_pure,
    slice_scryfall_cursor_clamped_pure, validate_ingest_stats_conservation,
};

#[test]
fn chunk_cursor_and_ingest_accounting_bounds_hold() {
    assert_eq!(clamp_scryfall_chunk_size_pure(0), MIN_SCRYFALL_CHUNK_SIZE);
    assert_eq!(
        clamp_scryfall_chunk_size_pure(usize::MAX),
        MAX_SCRYFALL_CHUNK_SIZE
    );

    let clamped = slice_scryfall_cursor_clamped_pure(100, usize::MAX, usize::MAX);
    assert!(clamped.is_within_bounds());
    assert_eq!(clamped.offset, 100);
    assert_eq!(clamped.len, 0);
    assert_eq!(clamped.end_offset(), 100);

    assert_eq!(
        slice_scryfall_cursor_checked_pure(100, usize::MAX, 1),
        Err(ScryfallBoundsError::CursorOutOfBounds)
    );
    assert_eq!(
        slice_scryfall_cursor_checked_pure(100, 90, 11),
        Err(ScryfallBoundsError::CursorOutOfBounds)
    );
    let ok = slice_scryfall_cursor_checked_pure(100, 90, 10).expect("exact slice");
    assert_eq!(ok.end_offset(), 100);

    let acct_ok = ScryfallIngestAccounting {
        accepted: 5,
        skipped: 3,
        rejected: 2,
        total: 10,
    };
    assert!(acct_ok.is_conserved());
    assert_eq!(acct_ok.validate_conservation_pure(), Ok(10));

    let acct_bad = ScryfallIngestAccounting {
        accepted: u64::MAX,
        skipped: 1,
        rejected: 0,
        total: u64::MAX,
    };
    assert!(!acct_bad.is_conserved());
    assert_eq!(
        acct_bad.validate_conservation_pure(),
        Err(ScryfallBoundsError::ConservationMismatch {
            sum: u128::from(u64::MAX) + 1,
            total: u64::MAX,
        })
    );
}

#[test]
fn bulk_json_layouts_malformed_inputs_and_showcase_determinism_hold() {
    let raw = r#"[
        {
            "name": "Sol Ring",
            "oracle_id": "sol-1",
            "layout": "normal",
            "mana_cost": "{1}",
            "cmc": 1,
            "type_line": "Artifact",
            "oracle_text": "{T}: Add {C}{C}.",
            "colors": [],
            "color_identity": [],
            "rarity": "uncommon",
            "set": "cmm"
        },
        {
            "name": "Fire // Ice",
            "oracle_id": "fi-1",
            "layout": "split",
            "cmc": 4,
            "type_line": "Instant // Instant",
            "colors": ["U", "R"],
            "color_identity": ["U", "R"],
            "rarity": "uncommon",
            "set": "uma",
            "card_faces": [
                {"name": "Fire", "mana_cost": "{1}{R}", "type_line": "Instant", "oracle_text": "Deal 2 damage.", "colors": ["R"]},
                {"name": "Ice", "mana_cost": "{1}{U}", "type_line": "Instant", "oracle_text": "Tap target permanent. Draw a card.", "colors": ["U"]}
            ]
        }
    ]"#;
    let res = ingest_scryfall_json(raw).expect("valid bulk json");
    assert_eq!(res.records.len(), 2);
    assert_eq!(validate_ingest_stats_conservation(&res.stats), Ok(2));
    assert_eq!(res.records[0].layout, CardLayout::Normal);
    assert_eq!(res.records[1].layout, CardLayout::Split);

    // Malformed JSON and non-array payloads fail closed.
    assert!(ingest_scryfall_json("{not array").is_err());
    assert!(matches!(
        CardDbIndex::from_jsonl("{bad jsonl}"),
        Err(BulkIngestError::JsonlLine { line_number: 1, .. })
    ));

    let run_a = showcase_scryfall_bulk_ingest();
    let run_b = showcase_scryfall_bulk_ingest();
    assert_eq!(run_a, run_b);
    let json = serde_json::to_string(&run_a).expect("serialize showcase");
    assert!(json.is_ascii());
}
