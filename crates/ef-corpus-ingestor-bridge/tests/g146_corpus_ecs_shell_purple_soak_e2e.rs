//! G146.61 E2E tests for `ef-corpus-ingestor-bridge`.
//!
//! Covers percent-encoding (`%25`, `%3a`, `%40`), dangerous URI scheme
//! (`blob:`, `javascript:`), control/invisible/bidi locator rejection, and
//! bounded ingest batch conservation.

#![forbid(unsafe_code)]

use ef_corpus_ingestor_bridge::{
    IngestBatchDisposition, IngestBatchVerifier, IngestorBridgeError, MAX_INGEST_BATCH_SIZE,
    SnapshotSource, clamp_ingest_batch_size_pure, validate_offline_locator,
};

#[test]
fn offline_locator_blocks_schemes_percent_encoding_and_invisible_bidi() {
    for bad in [
        "offline/%25/double.json",
        "offline/%252e/double.json",
        "offline/http%3a//example.invalid/a.json",
        "offline/user%40host/a.json",
        "blob:https://example.invalid/x",
        "javascript:alert(1)",
        "file:///etc/passwd",
        "offline/a\u{202E}b.json",
        "offline/a\u{200B}b.json",
        "offline/a\x00b.json",
        "offline/../escape.json",
    ] {
        assert!(
            matches!(
                validate_offline_locator(SnapshotSource::MtgJson, bad),
                Err(IngestorBridgeError::NetworkUriRejected { .. })
            ),
            "expected rejection for {bad:?}"
        );
    }

    assert!(validate_offline_locator(SnapshotSource::MtgJson, "offline/mtgjson/set.json").is_ok());

    assert_eq!(clamp_ingest_batch_size_pure(0), 1);
    assert_eq!(
        clamp_ingest_batch_size_pure(u32::MAX),
        MAX_INGEST_BATCH_SIZE
    );
    let mut verifier = IngestBatchVerifier::new(2);
    let good = "a".repeat(64);
    assert_eq!(
        verifier
            .ingest_record(SnapshotSource::MtgJson, 1, &good, false)
            .expect("accept 1"),
        IngestBatchDisposition::Accepted
    );
    assert_eq!(
        verifier
            .ingest_record(SnapshotSource::MtgJson, 1, &good, true)
            .expect("dup offset"),
        IngestBatchDisposition::Rejected
    );
    assert!(verifier.accounting().is_conserved(2));
}
