//! Corpus Ingestor Bridge Manifest & Batch Bounds QA (G140.93).
//!
//! Verifies:
//! - Offline locator checks reject all network URI schemes fail-closed.
//! - Five-source `OfflineCorpusBundle` validation rejects empty IDs, empty lists,
//!   duplicate sources, and missing required sources.
//! - SHA-256 content-address checks reject malformed, uppercase, short, and tampered
//!   digests as well as tampered payloads and bundle manifests.
//! - Bounded ingest batch verification enforces `1..=MAX_INGEST_BATCH_SIZE`, strict
//!   monotonic record offsets, exact `accepted + skipped + rejected == submitted`
//!   conservation, and `CounterOverflow` fail-closed guards.
//! - Canonical bundle SHA-256 digest is order-independent across input ordering,
//!   monotonic diff enforcement blocks card regressions, and showcase stays deterministic.

use std::collections::BTreeMap;

use ef_corpus_ingestor_bridge::{
    BUNDLE_SCHEMA_VERSION, DEFAULT_INGEST_BATCH_SIZE, IngestBatchAccounting,
    IngestBatchDisposition, IngestBatchState, IngestBatchVerifier, IngestBoundsError,
    IngestorBridgeError, LocalSnapshotInput, MAX_INGEST_BATCH_SIZE, MIN_INGEST_BATCH_SIZE,
    RecordCheckKind, SHA256_LOWER_HEX_LEN, SnapshotDiffReport, SnapshotSource,
    build_offline_bundle, clamp_ingest_batch_size_pure, enforce_monotonic_diff,
    run_corpus_ingestor_bridge_showcase, try_step_ingest_batch_pure,
    validate_digest_bytes_format_pure, validate_offline_locator, validate_sha256_hex,
    verify_bundle_integrity, verify_complete_five_source_bundle,
};

const VALID_HEX: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn make_snapshot(source: SnapshotSource, idx: usize) -> LocalSnapshotInput {
    LocalSnapshotInput {
        source,
        snapshot_id: format!("{}-rev-{idx}", source.as_str()),
        local_path: format!("snapshots/{}.json", source.as_str()),
        payload: format!("{{\"source\":\"{}\",\"rev\":{idx}}}", source.as_str()).into_bytes(),
        expected_sha256: None,
        record_count: 10 + idx,
        card_count: 100 + idx,
    }
}

fn five_inputs() -> (Vec<LocalSnapshotInput>, BTreeMap<SnapshotSource, Vec<u8>>) {
    let inputs: Vec<_> = SnapshotSource::ALL
        .into_iter()
        .enumerate()
        .map(|(i, s)| make_snapshot(s, i))
        .collect();
    let payloads = inputs
        .iter()
        .map(|inp| (inp.source, inp.payload.clone()))
        .collect();
    (inputs, payloads)
}

#[test]
fn offline_locator_and_five_source_manifest_validation_fail_closed() {
    for bad_uri in [
        "http://example.invalid/a.json",
        "https://example.invalid/a.json",
        "ftp://example.invalid/a.json",
        "ftps://example.invalid/a.json",
        "ws://example.invalid/a.json",
        "wss://example.invalid/a.json",
        "git://example.invalid/a.json",
        "ssh://example.invalid/a.json",
        "s3://bucket/a.json",
        "gs://bucket/a.json",
    ] {
        assert!(matches!(
            validate_offline_locator(SnapshotSource::MtgJson, bad_uri),
            Err(IngestorBridgeError::NetworkUriRejected { .. })
        ));
    }
    assert!(validate_offline_locator(SnapshotSource::MtgJson, "snapshots/mtgjson.json").is_ok());

    let (inputs, payloads) = five_inputs();
    let bundle =
        build_offline_bundle("bundle-five-001", inputs.clone()).expect("five-source bundle");
    assert_eq!(bundle.schema_version, BUNDLE_SCHEMA_VERSION);
    assert_eq!(bundle.sources_present, 5);
    assert_eq!(bundle.bundle_sha256.len(), SHA256_LOWER_HEX_LEN);
    verify_bundle_integrity(&bundle, &payloads).expect("bundle integrity holds");
    verify_complete_five_source_bundle(&bundle).expect("all five sources present");

    // Empty bundle id and empty input slice fail closed.
    assert!(matches!(
        build_offline_bundle("   ", inputs.clone()),
        Err(IngestorBridgeError::EmptyBundleId)
    ));
    assert!(matches!(
        build_offline_bundle("empty-001", Vec::new()),
        Err(IngestorBridgeError::EmptySourceList)
    ));

    // Duplicate source fails closed.
    let dup = vec![
        make_snapshot(SnapshotSource::MtgJson, 1),
        make_snapshot(SnapshotSource::MtgJson, 2),
    ];
    assert!(matches!(
        build_offline_bundle("dup-001", dup),
        Err(IngestorBridgeError::DuplicateSource {
            source_kind: SnapshotSource::MtgJson
        })
    ));

    // Missing required source fails five-source verification.
    let partial =
        build_offline_bundle("partial-001", inputs[..4].to_vec()).expect("partial bundle");
    assert!(matches!(
        verify_complete_five_source_bundle(&partial),
        Err(IngestorBridgeError::MissingRequiredSource {
            source_kind: SnapshotSource::XMage
        })
    ));
}

#[test]
fn content_address_sha256_and_tamper_rejection() {
    assert!(validate_digest_bytes_format_pure(VALID_HEX.as_bytes()));
    assert!(validate_sha256_hex(SnapshotSource::MtgJson, VALID_HEX).is_ok());

    for bad in [
        "",
        "abcd",
        &VALID_HEX.to_ascii_uppercase(),
        &format!("{}z", &VALID_HEX[..63]),
    ] {
        assert!(!validate_digest_bytes_format_pure(bad.as_bytes()));
        assert!(matches!(
            validate_sha256_hex(SnapshotSource::Moxfield, bad),
            Err(IngestorBridgeError::DigestFormatInvalid { .. })
        ));
    }

    // Mismatched expected SHA-256 fails closed at bundle build time.
    let mut bad_expected = make_snapshot(SnapshotSource::MtgJson, 1);
    bad_expected.expected_sha256 = Some(VALID_HEX.to_owned());
    assert!(matches!(
        build_offline_bundle("bad-sha-001", vec![bad_expected]),
        Err(IngestorBridgeError::DigestMismatch { .. })
    ));

    // Tampered payload bytes and tampered bundle digest fail closed on verify.
    let (inputs, mut payloads) = five_inputs();
    let bundle = build_offline_bundle("tamper-001", inputs).expect("valid bundle");

    let entry = payloads
        .get_mut(&SnapshotSource::Archidekt)
        .expect("present");
    entry[0] ^= 0xFF;
    assert!(matches!(
        verify_bundle_integrity(&bundle, &payloads),
        Err(IngestorBridgeError::DigestMismatch {
            source_kind: SnapshotSource::Archidekt,
            ..
        })
    ));

    let (_i2, clean_payloads) = five_inputs();
    let mut bad_bundle = bundle.clone();
    bad_bundle.bundle_sha256 = VALID_HEX.to_owned();
    assert!(matches!(
        verify_bundle_integrity(&bad_bundle, &clean_payloads),
        Err(IngestorBridgeError::BundleDigestMismatch { .. })
    ));
}

#[test]
fn batch_cap_monotonic_offset_and_accounting_conservation() {
    assert_eq!(clamp_ingest_batch_size_pure(0), MIN_INGEST_BATCH_SIZE);
    assert_eq!(
        clamp_ingest_batch_size_pure(DEFAULT_INGEST_BATCH_SIZE),
        DEFAULT_INGEST_BATCH_SIZE
    );
    assert_eq!(
        clamp_ingest_batch_size_pure(u32::MAX),
        MAX_INGEST_BATCH_SIZE
    );

    let mut verifier = IngestBatchVerifier::new(3);
    let steps = [
        (10, VALID_HEX, false, IngestBatchDisposition::Accepted),
        (10, VALID_HEX, false, IngestBatchDisposition::Rejected),
        (11, "BAD", false, IngestBatchDisposition::Rejected),
        (12, VALID_HEX, true, IngestBatchDisposition::Skipped),
        (15, VALID_HEX, false, IngestBatchDisposition::Accepted),
        (18, VALID_HEX, false, IngestBatchDisposition::Accepted),
        (20, VALID_HEX, false, IngestBatchDisposition::Rejected),
    ];
    for (offset, digest, already_present, expected) in steps {
        let got = verifier
            .ingest_record(SnapshotSource::Edhrec, offset, digest, already_present)
            .expect("step succeeds");
        assert_eq!(got, expected);
    }

    let acct = verifier.accounting();
    assert_eq!(acct.accepted, 3);
    assert_eq!(acct.skipped, 1);
    assert_eq!(acct.rejected, 3);
    assert!(acct.is_conserved(steps.len() as u64));
    assert_eq!(verifier.last_offset(), Some(18));

    let overflow_state = IngestBatchState {
        max_batch_size: 4,
        last_offset: Some(1),
        schema_version: BUNDLE_SCHEMA_VERSION,
        accounting: IngestBatchAccounting {
            accepted: 0,
            skipped: u32::MAX,
            rejected: 0,
        },
    };
    assert_eq!(
        try_step_ingest_batch_pure(overflow_state, 2, RecordCheckKind::AlreadyPresentSkip),
        Err(IngestBoundsError::CounterOverflow)
    );
    let rej_overflow = IngestBatchState {
        accounting: IngestBatchAccounting {
            accepted: 0,
            skipped: 0,
            rejected: u32::MAX,
        },
        ..overflow_state
    };
    assert_eq!(
        try_step_ingest_batch_pure(rej_overflow, 2, RecordCheckKind::InvalidDigest),
        Err(IngestBoundsError::CounterOverflow)
    );
}

#[test]
fn deterministic_bundle_digest_and_monotonic_diff_guard() {
    let (inputs, _) = five_inputs();
    let mut reversed = inputs.clone();
    reversed.reverse();

    let b1 = build_offline_bundle("canon-001", inputs).expect("forward bundle");
    let b2 = build_offline_bundle("canon-001", reversed).expect("reversed bundle");
    assert_eq!(b1.bundle_sha256, b2.bundle_sha256);
    assert_eq!(b1.total_bytes, b2.total_bytes);
    assert_eq!(b1.total_records, b2.total_records);

    let ok_diff = SnapshotDiffReport {
        source: SnapshotSource::MtgJson,
        previous_snapshot_id: "r1".to_owned(),
        next_snapshot_id: "r2".to_owned(),
        previous_card_count: 100,
        next_card_count: 105,
        card_count_delta: 5,
        unchanged_count: 100,
        added_keys: Vec::new(),
        removed_keys: Vec::new(),
        modified_records: Vec::new(),
        monotonic_passed: true,
        diff_sha256: VALID_HEX.to_owned(),
    };
    assert!(enforce_monotonic_diff(&ok_diff).is_ok());

    let regressed_diff = SnapshotDiffReport {
        next_card_count: 99,
        card_count_delta: -1,
        monotonic_passed: false,
        ..ok_diff
    };
    assert!(matches!(
        enforce_monotonic_diff(&regressed_diff),
        Err(IngestorBridgeError::MonotonicCardRegression {
            source_kind: SnapshotSource::MtgJson,
            previous_cards: 100,
            next_cards: 99,
        })
    ));

    let s1 = run_corpus_ingestor_bridge_showcase();
    let s2 = run_corpus_ingestor_bridge_showcase();
    assert_eq!(s1.bundle.bundle_sha256, s2.bundle.bundle_sha256);
}
