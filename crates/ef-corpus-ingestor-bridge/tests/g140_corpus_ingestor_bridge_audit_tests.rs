#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_corpus_ingestor_bridge::{
    BUNDLE_SCHEMA_VERSION, IngestorBridgeError, LocalSnapshotInput, MAX_LOCATOR_LEN,
    MAX_SNAPSHOT_PAYLOAD_BYTES, SnapshotDiffReport, SnapshotSource, build_offline_bundle,
    compute_bundle_sha256, enforce_monotonic_diff, validate_offline_locator,
    verify_bundle_integrity,
};

fn sample_bundle() -> (
    ef_corpus_ingestor_bridge::OfflineCorpusBundle,
    BTreeMap<SnapshotSource, Vec<u8>>,
) {
    let payload = br#"{"cards":["Sol Ring"]}"#.to_vec();
    let input = LocalSnapshotInput {
        source: SnapshotSource::MtgJson,
        snapshot_id: "audit-snap-1".to_owned(),
        local_path: "offline/snapshots/mtgjson/audit.json".to_owned(),
        payload: payload.clone(),
        expected_sha256: None,
        record_count: 1,
        card_count: 1,
    };
    let bundle = build_offline_bundle("audit-bundle", vec![input]).expect("valid bundle");
    let mut payloads = BTreeMap::new();
    let _ = payloads.insert(SnapshotSource::MtgJson, payload);
    (bundle, payloads)
}

#[test]
fn locator_rejects_traversal_control_bytes_generic_schemes_and_overlong_paths() {
    let overlong = format!("snapshots/{}.json", "a".repeat(MAX_LOCATOR_LEN));
    for bad in [
        "../secret.json",
        "snapshots/../../etc/passwd",
        r"snapshots\..\secret.json",
        "snapshots/a\0b.json",
        "snapshots/a\nb.json",
        "//example.invalid/cards.json",
        "gopher://example.invalid/cards.json",
        "file:///etc/passwd",
        "data:text/plain,hello",
        "http:example.invalid/cards.json",
        overlong.as_str(),
    ] {
        let err = validate_offline_locator(SnapshotSource::MtgJson, bad)
            .expect_err("unsafe locator must be rejected");
        match err {
            IngestorBridgeError::NetworkUriRejected { uri, .. } => {
                assert!(uri.len() <= 256);
                assert!(!uri.bytes().any(|b| b < 0x20 || b == 0x7f));
            }
            other => panic!("expected NetworkUriRejected, got {other:?}"),
        }
    }

    assert!(validate_offline_locator(SnapshotSource::MtgJson, "offline/mtgjson/a..b.json").is_ok());
    assert!(validate_offline_locator(SnapshotSource::XMage, "/var/cache/ef/xmage.json").is_ok());
}

#[test]
fn verify_bundle_integrity_rejects_tampered_headers_aggregates_and_oversized_entries() {
    let (base, payloads) = sample_bundle();
    verify_bundle_integrity(&base, &payloads).expect("baseline verifies");

    let mut bad_schema = base.clone();
    bad_schema.schema_version = BUNDLE_SCHEMA_VERSION + 1;
    assert!(matches!(
        verify_bundle_integrity(&bad_schema, &payloads),
        Err(IngestorBridgeError::BundleDigestMismatch { .. })
    ));

    let mut bad_offline = base.clone();
    bad_offline.offline_only = false;
    assert!(matches!(
        verify_bundle_integrity(&bad_offline, &payloads),
        Err(IngestorBridgeError::BundleDigestMismatch { .. })
    ));

    let mut bad_sources = base.clone();
    bad_sources.sources_present = 99;
    assert!(matches!(
        verify_bundle_integrity(&bad_sources, &payloads),
        Err(IngestorBridgeError::BundleDigestMismatch { .. })
    ));

    let mut bad_total_bytes = base.clone();
    bad_total_bytes.total_bytes = bad_total_bytes.total_bytes.saturating_add(1);
    assert!(matches!(
        verify_bundle_integrity(&bad_total_bytes, &payloads),
        Err(IngestorBridgeError::BundleDigestMismatch { .. })
    ));

    let mut bad_total_records = base.clone();
    bad_total_records.total_records = bad_total_records.total_records.saturating_add(1);
    assert!(matches!(
        verify_bundle_integrity(&bad_total_records, &payloads),
        Err(IngestorBridgeError::BundleDigestMismatch { .. })
    ));

    let mut bad_total_cards = base.clone();
    bad_total_cards.total_cards = bad_total_cards.total_cards.saturating_add(1);
    assert!(matches!(
        verify_bundle_integrity(&bad_total_cards, &payloads),
        Err(IngestorBridgeError::BundleDigestMismatch { .. })
    ));

    let mut bad_entry_flag = base.clone();
    bad_entry_flag.entries[0].offline_verified = false;
    bad_entry_flag.bundle_sha256 = compute_bundle_sha256(&bad_entry_flag.entries);
    assert!(matches!(
        verify_bundle_integrity(&bad_entry_flag, &payloads),
        Err(IngestorBridgeError::BundleDigestMismatch { .. })
    ));

    let mut oversized = base;
    let oversized_len = (MAX_SNAPSHOT_PAYLOAD_BYTES as u64).saturating_add(1);
    oversized.entries[0].byte_len = oversized_len;
    oversized.total_bytes = oversized_len;
    oversized.bundle_sha256 = compute_bundle_sha256(&oversized.entries);
    assert!(matches!(
        verify_bundle_integrity(&oversized, &payloads),
        Err(IngestorBridgeError::ByteLengthMismatch { .. })
    ));
}

#[test]
fn enforce_monotonic_diff_rejects_spoofed_pass_flag() {
    let spoofed = SnapshotDiffReport {
        source: SnapshotSource::MtgJson,
        previous_snapshot_id: "r1".to_owned(),
        next_snapshot_id: "r2".to_owned(),
        added_keys: Vec::new(),
        modified_records: Vec::new(),
        removed_keys: Vec::new(),
        unchanged_count: 10,
        previous_card_count: 100,
        next_card_count: 95,
        card_count_delta: -5,
        monotonic_passed: true,
        diff_sha256: "0".repeat(64),
    };
    assert!(matches!(
        enforce_monotonic_diff(&spoofed),
        Err(IngestorBridgeError::MonotonicCardRegression {
            source_kind: SnapshotSource::MtgJson,
            previous_cards: 100,
            next_cards: 95,
        })
    ));
}
