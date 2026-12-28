//! Integration tests for bounded set-ingest manifest entry caps, collector-number
//! range validation, and duplicate-free ingestion accounting.

use ef_set_ingest_cli::{
    IngestManifestEntry, MAX_MANIFEST_ENTRIES_CAP, MAX_SET_COLLECTOR_TOTAL, SetIngestBoundsError,
    check_ingest_accounting_pure, clamp_manifest_entry_cap_pure, ingest_manifest_entries_bounded,
    validate_collector_number_pure,
};

#[test]
fn validates_manifest_caps_and_collector_number_ranges() {
    assert_eq!(clamp_manifest_entry_cap_pure(500, 256), 256);
    assert_eq!(clamp_manifest_entry_cap_pure(100, 256), 100);

    assert_eq!(
        validate_collector_number_pure(1, 0),
        Err(SetIngestBoundsError::ZeroCollectorTotal)
    );
    assert_eq!(
        validate_collector_number_pure(1, MAX_SET_COLLECTOR_TOTAL + 1),
        Err(SetIngestBoundsError::CollectorTotalTooLarge {
            total: MAX_SET_COLLECTOR_TOTAL + 1,
            max: MAX_SET_COLLECTOR_TOTAL,
        })
    );
    assert_eq!(
        validate_collector_number_pure(0, 100),
        Err(SetIngestBoundsError::CollectorNumberOutOfRange {
            number: 0,
            total: 100,
        })
    );
    assert_eq!(
        validate_collector_number_pure(101, 100),
        Err(SetIngestBoundsError::CollectorNumberOutOfRange {
            number: 101,
            total: 100,
        })
    );
    assert!(validate_collector_number_pure(1, 100).is_ok());
    assert!(validate_collector_number_pure(100, 100).is_ok());

    assert!(check_ingest_accounting_pure(3, 2, 1, 6));
    assert!(!check_ingest_accounting_pure(3, 2, 2, 6));
    assert!(!check_ingest_accounting_pure(u64::MAX, 1, 0, u64::MAX));
}

#[test]
fn ingest_manifest_deduplicates_and_conserves_exact_counts() {
    assert_eq!(
        ingest_manifest_entries_bounded(&[], 10, 0),
        Err(SetIngestBoundsError::ZeroEntryCap)
    );
    assert_eq!(
        ingest_manifest_entries_bounded(&[], 10, MAX_MANIFEST_ENTRIES_CAP + 1),
        Err(SetIngestBoundsError::EntryCapTooLarge {
            cap: MAX_MANIFEST_ENTRIES_CAP + 1,
            max: MAX_MANIFEST_ENTRIES_CAP,
        })
    );

    let entries = vec![
        IngestManifestEntry {
            collector_number: 1,
            card_id: "card-001".to_owned(),
        },
        IngestManifestEntry {
            collector_number: 2,
            card_id: "card-002".to_owned(),
        },
        // Duplicate card_id
        IngestManifestEntry {
            collector_number: 3,
            card_id: "card-001".to_owned(),
        },
        // Duplicate collector_number
        IngestManifestEntry {
            collector_number: 2,
            card_id: "card-004".to_owned(),
        },
        // Empty card_id
        IngestManifestEntry {
            collector_number: 4,
            card_id: "   ".to_owned(),
        },
        // Out-of-range collector_number
        IngestManifestEntry {
            collector_number: 99,
            card_id: "card-099".to_owned(),
        },
        // Valid but exceeds max_entries cap (2)
        IngestManifestEntry {
            collector_number: 5,
            card_id: "card-005".to_owned(),
        },
    ];

    let summary =
        ingest_manifest_entries_bounded(&entries, 20, 2).expect("valid bounded ingest run");
    assert_eq!(summary.total_entries, 7);
    assert_eq!(summary.accepted, 2);
    assert_eq!(summary.skipped_duplicates, 2);
    assert_eq!(summary.rejected, 3);
    assert!(summary.accounting_verified);
}
