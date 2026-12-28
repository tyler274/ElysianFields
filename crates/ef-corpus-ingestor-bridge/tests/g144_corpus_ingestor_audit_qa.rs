#![forbid(unsafe_code)]

use ef_corpus_ingestor_bridge::{
    IngestBatchDisposition, IngestBatchVerifier, IngestorBridgeError, MAX_INGEST_BATCH_SIZE,
    MAX_LOCATOR_LEN, SnapshotSource, clamp_ingest_batch_size_pure, validate_offline_locator,
};

#[test]
fn offline_locator_rejects_invisible_bidi_unicode_sep_and_encoded_traversal() {
    let bad_locators = [
        "offline/a\u{200B}b.json",
        "offline/a\u{202E}b.json",
        "offline/a\u{00AD}\u{FEFF}b.json",
        "offline/a\u{2215}..b.json",
        "offline/a\u{FF0F}b.json",
        "offline/a\u{FF3C}b.json",
        "offline/%2e%2e/escape.json",
        "offline/%2fescape.json",
        "offline/%5cescape.json",
        "offline/nul%00.json",
        "offline/%252e%252e/double.json",
        "offline/\u{0085}ctrl.json",
    ];
    for bad in bad_locators {
        let err = validate_offline_locator(SnapshotSource::MtgJson, bad).unwrap_err();
        match err {
            IngestorBridgeError::NetworkUriRejected { uri, .. } => {
                assert!(!uri.chars().any(char::is_control));
                assert!(!uri.contains('\u{202E}'));
                assert!(!uri.contains('\u{200B}'));
            }
            other => panic!("expected NetworkUriRejected for {bad:?}, got {other:?}"),
        }
    }

    let overlong = format!("offline/{}.json", "a".repeat(MAX_LOCATOR_LEN));
    assert!(validate_offline_locator(SnapshotSource::MtgJson, &overlong).is_err());
    assert!(validate_offline_locator(SnapshotSource::XMage, "/var/cache/ef/xmage.json").is_ok());
    assert!(validate_offline_locator(SnapshotSource::MtgJson, "offline/mtgjson/a..b.json").is_ok());
}

#[test]
fn ingest_batch_verifier_clamps_caps_and_enforces_monotonic_offsets() {
    assert_eq!(clamp_ingest_batch_size_pure(0), 1);
    assert_eq!(
        clamp_ingest_batch_size_pure(u32::MAX),
        MAX_INGEST_BATCH_SIZE
    );

    let good_digest = "0".repeat(64);
    let bad_digest = "Z".repeat(64);
    let mut verifier = IngestBatchVerifier::new(1);

    assert_eq!(
        verifier
            .ingest_record(SnapshotSource::MtgJson, 10, &good_digest, false)
            .expect("step 1"),
        IngestBatchDisposition::Accepted
    );
    assert_eq!(
        verifier
            .ingest_record(SnapshotSource::MtgJson, 10, &good_digest, true)
            .expect("dup offset rejected"),
        IngestBatchDisposition::Rejected
    );
    assert_eq!(
        verifier
            .ingest_record(SnapshotSource::MtgJson, 11, &bad_digest, false)
            .expect("bad digest rejected"),
        IngestBatchDisposition::Rejected
    );
    assert_eq!(
        verifier
            .ingest_record(SnapshotSource::MtgJson, 12, &good_digest, false)
            .expect("cap reached rejected"),
        IngestBatchDisposition::Rejected
    );
    assert!(verifier.accounting().is_conserved(4));
    assert_eq!(verifier.accounting().accepted, 1);
    assert_eq!(verifier.accounting().rejected, 3);
}
