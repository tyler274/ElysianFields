use ef_scryfall_bulk_ingest::{
    DEFAULT_SCRYFALL_CHUNK_SIZE, IngestStats, MAX_SCRYFALL_CHUNK_SIZE, MIN_SCRYFALL_CHUNK_SIZE,
    SCRYFALL_BOUNDS_KANI_HARNESS_COUNT, ScryfallBoundsError, ScryfallIngestAccounting,
    clamp_scryfall_chunk_size_pure, slice_scryfall_cursor_checked_pure,
    slice_scryfall_cursor_clamped_pure, validate_ingest_stats_conservation,
};

#[test]
fn chunk_and_cursor_bounds_are_overflow_safe() {
    assert_eq!(SCRYFALL_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_scryfall_chunk_size_pure(0), MIN_SCRYFALL_CHUNK_SIZE);
    assert_eq!(
        clamp_scryfall_chunk_size_pure(usize::MAX),
        MAX_SCRYFALL_CHUNK_SIZE
    );

    let slice = slice_scryfall_cursor_clamped_pure(300, 250, DEFAULT_SCRYFALL_CHUNK_SIZE);
    assert_eq!(slice.offset, 250);
    assert_eq!(slice.len, 50);
    assert_eq!(slice.end_offset(), 300);
    assert!(slice.is_within_bounds());

    assert_eq!(
        slice_scryfall_cursor_checked_pure(100, usize::MAX, 1),
        Err(ScryfallBoundsError::CursorOutOfBounds)
    );
    assert_eq!(
        slice_scryfall_cursor_checked_pure(100, 90, 11),
        Err(ScryfallBoundsError::CursorOutOfBounds)
    );
    assert!(slice_scryfall_cursor_checked_pure(100, 90, 10).is_ok());
}

#[test]
fn accounting_and_ingest_stats_conserve_exact_totals() {
    let ok_acct = ScryfallIngestAccounting {
        accepted: 80,
        skipped: 15,
        rejected: 5,
        total: 100,
    };
    assert!(ok_acct.is_conserved());
    assert_eq!(ok_acct.validate_conservation_pure(), Ok(100));

    let bad_acct = ScryfallIngestAccounting {
        accepted: 80,
        skipped: 15,
        rejected: 4,
        total: 100,
    };
    assert_eq!(
        bad_acct.validate_conservation_pure(),
        Err(ScryfallBoundsError::ConservationMismatch {
            sum: 99,
            total: 100,
        })
    );

    let stats = IngestStats {
        input_entries: 120,
        ingested_cards: 90,
        skipped_non_playable: 12,
        skipped_duplicates: 18,
        multi_face_cards: 7,
    };
    assert_eq!(validate_ingest_stats_conservation(&stats), Ok(120));
}
