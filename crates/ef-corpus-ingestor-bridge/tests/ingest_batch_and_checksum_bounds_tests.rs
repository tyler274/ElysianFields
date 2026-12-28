use ef_corpus_ingestor_bridge::{
    BUNDLE_SCHEMA_VERSION, INGESTOR_BOUNDS_KANI_HARNESS_COUNT, IngestBatchAccounting,
    IngestBatchDisposition, IngestBatchState, IngestBatchVerifier, IngestBoundsError,
    MAX_INGEST_BATCH_SIZE, MIN_INGEST_BATCH_SIZE, RecordCheckKind, SHA256_LOWER_HEX_LEN,
    SnapshotSource, clamp_ingest_batch_size_pure, try_step_ingest_batch_pure,
    validate_digest_bytes_format_pure, validate_monotonic_record_offset_pure,
};

const VALID_DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn batch_size_offset_and_digest_guards() {
    assert_eq!(clamp_ingest_batch_size_pure(0), MIN_INGEST_BATCH_SIZE);
    assert_eq!(
        clamp_ingest_batch_size_pure(u32::MAX),
        MAX_INGEST_BATCH_SIZE
    );
    assert_eq!(INGESTOR_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(SHA256_LOWER_HEX_LEN, 64);

    assert_eq!(validate_monotonic_record_offset_pure(None, 0), Ok(0));
    assert_eq!(validate_monotonic_record_offset_pure(Some(10), 11), Ok(11));
    assert_eq!(
        validate_monotonic_record_offset_pure(Some(10), 10),
        Err(IngestBoundsError::NonMonotonicOffset {
            prev: 10,
            candidate: 10,
        })
    );
    assert!(validate_digest_bytes_format_pure(VALID_DIGEST.as_bytes()));
    assert!(!validate_digest_bytes_format_pure(b"deadbeef"));
    assert!(!validate_digest_bytes_format_pure(
        VALID_DIGEST.to_ascii_uppercase().as_bytes()
    ));
}

#[test]
fn verifier_enforces_cap_monotonic_offsets_and_accounting() {
    let mut verifier = IngestBatchVerifier::new(2);
    assert_eq!(verifier.max_batch_size(), 2);
    assert_eq!(verifier.schema_version(), BUNDLE_SCHEMA_VERSION);

    assert_eq!(
        verifier.ingest_record(SnapshotSource::MtgJson, 5, VALID_DIGEST, false),
        Ok(IngestBatchDisposition::Accepted)
    );
    assert_eq!(
        verifier.ingest_record(SnapshotSource::MtgJson, 5, VALID_DIGEST, false),
        Ok(IngestBatchDisposition::Rejected)
    );
    assert_eq!(
        verifier.ingest_record(SnapshotSource::Moxfield, 6, "BAD", false),
        Ok(IngestBatchDisposition::Rejected)
    );
    assert_eq!(
        verifier.ingest_record(SnapshotSource::Archidekt, 7, VALID_DIGEST, true),
        Ok(IngestBatchDisposition::Skipped)
    );
    assert_eq!(
        verifier.ingest_record(SnapshotSource::Edhrec, 9, VALID_DIGEST, false),
        Ok(IngestBatchDisposition::Accepted)
    );
    assert_eq!(
        verifier.ingest_record(SnapshotSource::XMage, 12, VALID_DIGEST, false),
        Ok(IngestBatchDisposition::Rejected)
    );

    let acct = verifier.accounting();
    assert_eq!(acct.accepted, 2);
    assert_eq!(acct.skipped, 1);
    assert_eq!(acct.rejected, 3);
    assert!(acct.is_conserved(6));
    assert_eq!(verifier.last_offset(), Some(9));
}

#[test]
fn overflow_fails_closed() {
    let state = IngestBatchState {
        max_batch_size: 4,
        last_offset: Some(1),
        schema_version: BUNDLE_SCHEMA_VERSION,
        accounting: IngestBatchAccounting {
            accepted: 0,
            skipped: 0,
            rejected: u32::MAX,
        },
    };
    assert_eq!(
        try_step_ingest_batch_pure(state, 1, RecordCheckKind::InvalidDigest),
        Err(IngestBoundsError::CounterOverflow)
    );
}
