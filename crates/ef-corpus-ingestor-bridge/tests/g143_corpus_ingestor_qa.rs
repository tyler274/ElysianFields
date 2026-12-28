//! G143.37 QA suite for `ef-corpus-ingestor-bridge`.
//!
//! Covers offline locator and lowercase SHA-256 hex validation, ingest batch
//! clamping and monotonic offset checks, exact disposition conservation, and
//! deterministic showcase report verification.

#![forbid(unsafe_code)]

use ef_corpus_ingestor_bridge::{
    DEFAULT_INGEST_BATCH_SIZE, IngestBatchAccounting, IngestBatchState, IngestBoundsError,
    MAX_INGEST_BATCH_SIZE, MIN_INGEST_BATCH_SIZE, RecordCheckKind, SHA256_LOWER_HEX_LEN,
    SnapshotSource, clamp_ingest_batch_size_pure, run_corpus_ingestor_bridge_showcase,
    try_step_ingest_batch_pure, validate_digest_bytes_format_pure,
    validate_monotonic_record_offset_pure, validate_offline_locator, validate_sha256_hex,
};

#[test]
fn offline_locator_and_sha256_hex_reject_network_traversal_and_bad_digests() {
    for bad in [
        "",
        "   ",
        "../secret.json",
        "local_mirror/../../secret.json",
        "https://example.invalid/cards.json",
        "http://example.invalid/cards.json",
        "file:///etc/passwd",
        "//server/share/cards.json",
        "local_mirror/bad\nname.json",
    ] {
        assert!(
            validate_offline_locator(SnapshotSource::MtgJson, bad).is_err(),
            "expected locator rejection for {bad:?}"
        );
    }
    assert!(
        validate_offline_locator(SnapshotSource::MtgJson, "local_mirror/mtg/cards.json").is_ok()
    );

    let good_hex = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    assert_eq!(good_hex.len(), SHA256_LOWER_HEX_LEN);
    assert!(validate_sha256_hex(SnapshotSource::MtgJson, good_hex).is_ok());
    assert!(validate_digest_bytes_format_pure(good_hex.as_bytes()));

    for bad_hex in [
        "",
        "e3b0c442",
        "E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855",
        "g3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    ] {
        assert!(validate_sha256_hex(SnapshotSource::MtgJson, bad_hex).is_err());
        assert!(!validate_digest_bytes_format_pure(bad_hex.as_bytes()));
    }
}

#[test]
fn ingest_batch_monotonic_offsets_accounting_conservation_and_showcase() {
    assert_eq!(clamp_ingest_batch_size_pure(0), MIN_INGEST_BATCH_SIZE);
    assert_eq!(
        clamp_ingest_batch_size_pure(u32::MAX),
        MAX_INGEST_BATCH_SIZE
    );
    assert_eq!(validate_monotonic_record_offset_pure(None, 0), Ok(0));
    assert_eq!(validate_monotonic_record_offset_pure(Some(10), 11), Ok(11));
    assert_eq!(
        validate_monotonic_record_offset_pure(Some(10), 10),
        Err(IngestBoundsError::NonMonotonicOffset {
            prev: 10,
            candidate: 10
        })
    );

    let init = IngestBatchState {
        max_batch_size: DEFAULT_INGEST_BATCH_SIZE,
        last_offset: None,
        schema_version: 1,
        accounting: IngestBatchAccounting::default(),
    };
    let (s1, d1) =
        try_step_ingest_batch_pure(init, 1, RecordCheckKind::ValidFresh).expect("step 1");
    let (s2, d2) =
        try_step_ingest_batch_pure(s1, 2, RecordCheckKind::AlreadyPresentSkip).expect("step 2");
    let (s3, d3) =
        try_step_ingest_batch_pure(s2, 3, RecordCheckKind::InvalidDigest).expect("step 3");
    assert_ne!(d1, d2);
    assert_ne!(d2, d3);
    assert_eq!(s3.accounting.accepted, 1);
    assert_eq!(s3.accounting.skipped, 1);
    assert_eq!(s3.accounting.rejected, 1);
    assert!(s3.accounting.is_conserved(3));

    let rep_a = run_corpus_ingestor_bridge_showcase();
    let rep_b = run_corpus_ingestor_bridge_showcase();
    assert_eq!(rep_a.bundle.bundle_sha256, rep_b.bundle.bundle_sha256);
    assert!(rep_a.showcase_passed);
}
