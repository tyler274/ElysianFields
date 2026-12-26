//! Integration tests for `ef-corpus-ingestor-bridge`.

use std::collections::BTreeMap;

use ef_corpus_ingestor_bridge::{
    BUNDLE_SCHEMA_VERSION, BundleDeltaKind, CorpusIngestorBridgeReport, IngestorBridgeError,
    LocalSnapshotInput, SnapshotRecord, SnapshotSource, SnapshotState, build_offline_bundle,
    diff_bundle_manifests, diff_snapshots, diff_snapshots_monotonic, enforce_monotonic_diff,
    parse_local_mtgjson_import, run_corpus_ingestor_bridge_showcase,
    run_corpus_ingestor_bridge_showcase_json, stream_mtgjson_atomic_card_count,
    validate_offline_locator, validate_sha256_hex, verify_bundle_integrity,
    verify_complete_five_source_bundle,
};
use ef_mtg_bulk::archetype_100_atomic_json;
use ef_mtg_importer::sha256_hex;

fn sample_input(
    source: SnapshotSource,
    id: &str,
    payload: &[u8],
    cards: usize,
) -> LocalSnapshotInput {
    LocalSnapshotInput {
        source,
        snapshot_id: id.to_owned(),
        local_path: format!("offline/snapshots/{}/{id}.json", source.as_str()),
        payload: payload.to_vec(),
        expected_sha256: Some(sha256_hex(payload)),
        record_count: 1,
        card_count: cards,
    }
}

fn five_source_inputs_and_payloads() -> (Vec<LocalSnapshotInput>, BTreeMap<SnapshotSource, Vec<u8>>)
{
    let entries = [
        (
            SnapshotSource::XMage,
            "xmage-01",
            br#"{"xmage":true}"#.as_slice(),
            20,
        ),
        (
            SnapshotSource::Edhrec,
            "edhrec-01",
            br#"{"edhrec":true}"#.as_slice(),
            40,
        ),
        (
            SnapshotSource::Moxfield,
            "mox-01",
            br#"{"moxfield":true}"#.as_slice(),
            100,
        ),
        (
            SnapshotSource::Archidekt,
            "arc-01",
            br#"{"archidekt":true}"#.as_slice(),
            100,
        ),
        (
            SnapshotSource::MtgJson,
            "mtgjson-01",
            br#"{"mtgjson":true}"#.as_slice(),
            100,
        ),
    ];

    let mut inputs = Vec::with_capacity(entries.len());
    let mut payloads = BTreeMap::new();
    for (source, id, bytes, cards) in entries {
        inputs.push(sample_input(source, id, bytes, cards));
        let _ = payloads.insert(source, bytes.to_vec());
    }
    (inputs, payloads)
}

#[test]
fn builds_and_verifies_five_source_bundle_in_canonical_order() {
    let (inputs, payloads) = five_source_inputs_and_payloads();
    let bundle = build_offline_bundle("bundle-five-source", inputs).expect("valid 5-source bundle");

    assert_eq!(bundle.schema_version, BUNDLE_SCHEMA_VERSION);
    assert_eq!(bundle.bundle_id, "bundle-five-source");
    assert_eq!(bundle.sources_present, 5);
    assert_eq!(bundle.total_cards, 360);
    assert_eq!(bundle.total_records, 5);
    assert!(bundle.offline_only);
    assert_eq!(bundle.bundle_sha256.len(), 64);

    let ordered_sources: Vec<SnapshotSource> =
        bundle.entries.iter().map(|entry| entry.source).collect();
    assert_eq!(ordered_sources, SnapshotSource::ALL.to_vec());

    verify_complete_five_source_bundle(&bundle).expect("all five sources present");
    verify_bundle_integrity(&bundle, &payloads).expect("bundle integrity valid");
}

#[test]
fn rejects_tampered_payload_during_bundle_build() {
    let payload = br#"{"cards":["Lightning Bolt"]}"#;
    let wrong_digest = sha256_hex(br#"{"cards":["Shock"]}"#);
    let input = LocalSnapshotInput {
        source: SnapshotSource::MtgJson,
        snapshot_id: "tampered-build".to_owned(),
        local_path: "offline/snapshots/mtgjson/cards.json".to_owned(),
        payload: payload.to_vec(),
        expected_sha256: Some(wrong_digest.clone()),
        record_count: 1,
        card_count: 1,
    };

    let err =
        build_offline_bundle("bad-digest", vec![input]).expect_err("digest mismatch must fail");
    assert!(matches!(
        err,
        IngestorBridgeError::DigestMismatch {
            source_kind: SnapshotSource::MtgJson,
            expected,
            ..
        } if expected == wrong_digest
    ));
}

#[test]
fn rejects_tampered_payload_during_bundle_reverification() {
    let (inputs, mut payloads) = five_source_inputs_and_payloads();
    let bundle = build_offline_bundle("reverify-tamper", inputs).expect("valid bundle");

    let archidekt = payloads
        .get_mut(&SnapshotSource::Archidekt)
        .expect("present");
    archidekt[2] ^= 0xFF;

    let err = verify_bundle_integrity(&bundle, &payloads).expect_err("tampered payload must fail");
    assert!(matches!(
        err,
        IngestorBridgeError::DigestMismatch {
            source_kind: SnapshotSource::Archidekt,
            ..
        }
    ));
}

#[test]
fn rejects_bundle_digest_tampering_even_with_valid_payloads() {
    let (inputs, payloads) = five_source_inputs_and_payloads();
    let mut bundle = build_offline_bundle("tampered-seal", inputs).expect("valid bundle");
    bundle.bundle_sha256 = "0".repeat(64);

    let err = verify_bundle_integrity(&bundle, &payloads).expect_err("tampered seal must fail");
    assert!(matches!(
        err,
        IngestorBridgeError::BundleDigestMismatch { .. }
    ));
}

#[test]
fn rejects_byte_length_mismatch_and_missing_payload() {
    let (inputs, mut payloads) = five_source_inputs_and_payloads();
    let bundle = build_offline_bundle("length-and-missing", inputs).expect("valid bundle");

    let edhrec = payloads.get_mut(&SnapshotSource::Edhrec).expect("present");
    edhrec.push(b' ');
    let err = verify_bundle_integrity(&bundle, &payloads).expect_err("length mismatch must fail");
    assert!(matches!(
        err,
        IngestorBridgeError::ByteLengthMismatch {
            source_kind: SnapshotSource::Edhrec,
            ..
        }
    ));

    let _ = payloads.remove(&SnapshotSource::XMage);
    let err = verify_bundle_integrity(&bundle, &payloads).expect_err("missing payload must fail");
    assert!(matches!(
        err,
        IngestorBridgeError::ByteLengthMismatch { .. } | IngestorBridgeError::MissingPayload { .. }
    ));

    let (_inputs2, mut payloads2) = five_source_inputs_and_payloads();
    let _ = payloads2.remove(&SnapshotSource::XMage);
    let err =
        verify_bundle_integrity(&bundle, &payloads2).expect_err("missing XMage payload must fail");
    assert!(matches!(
        err,
        IngestorBridgeError::MissingPayload {
            source_kind: SnapshotSource::XMage,
        }
    ));
}

#[test]
fn rejects_network_uris_and_empty_locators() {
    for uri in [
        "https://mtgjson.com/api/v5/AtomicCards.json",
        "http://moxfield.com/decks/abc",
        "ftp://mirror.invalid/archidekt.json",
        "s3://bucket/edhrec.json",
        "   ",
    ] {
        let err = validate_offline_locator(SnapshotSource::MtgJson, uri)
            .expect_err("network or empty locator must fail closed");
        assert!(matches!(
            err,
            IngestorBridgeError::NetworkUriRejected { .. }
        ));
    }

    validate_offline_locator(SnapshotSource::MtgJson, "offline/mtgjson/AtomicCards.json")
        .expect("relative local path accepted");
    validate_offline_locator(SnapshotSource::XMage, "/var/cache/ef/xmage.json")
        .expect("absolute local path accepted");
}

#[test]
fn rejects_malformed_sha256_hex_digests() {
    let valid = sha256_hex(b"hello");
    validate_sha256_hex(SnapshotSource::MtgJson, &valid).expect("valid lowercase sha256");

    let upper = valid.to_ascii_uppercase();
    assert!(matches!(
        validate_sha256_hex(SnapshotSource::MtgJson, &upper),
        Err(IngestorBridgeError::DigestFormatInvalid { .. })
    ));
    assert!(matches!(
        validate_sha256_hex(SnapshotSource::MtgJson, "abcd"),
        Err(IngestorBridgeError::DigestFormatInvalid { .. })
    ));
    let mut non_hex = valid;
    non_hex.replace_range(0..1, "z");
    assert!(matches!(
        validate_sha256_hex(SnapshotSource::MtgJson, &non_hex),
        Err(IngestorBridgeError::DigestFormatInvalid { .. })
    ));
}

#[test]
fn rejects_empty_bundle_id_empty_list_duplicate_source_and_empty_payload() {
    assert!(matches!(
        build_offline_bundle("   ", Vec::new()),
        Err(IngestorBridgeError::EmptyBundleId)
    ));
    assert!(matches!(
        build_offline_bundle("empty-list", Vec::new()),
        Err(IngestorBridgeError::EmptySourceList)
    ));
    assert!(matches!(
        build_offline_bundle(
            "empty-payload",
            vec![sample_input(SnapshotSource::Moxfield, "m1", b"", 0)]
        ),
        Err(IngestorBridgeError::EmptyPayload {
            source_kind: SnapshotSource::Moxfield,
        })
    ));

    let dup = vec![
        sample_input(SnapshotSource::Edhrec, "e1", b"{}", 1),
        sample_input(SnapshotSource::Edhrec, "e2", b"{}", 1),
    ];
    assert!(matches!(
        build_offline_bundle("dup-source", dup),
        Err(IngestorBridgeError::DuplicateSource {
            source_kind: SnapshotSource::Edhrec,
        })
    ));
}

#[test]
fn complete_five_source_check_reports_missing_source() {
    let input = sample_input(
        SnapshotSource::MtgJson,
        "only-mtgjson",
        br#"{"ok":true}"#,
        10,
    );
    let bundle = build_offline_bundle("partial", vec![input]).expect("single-source bundle valid");

    let err = verify_complete_five_source_bundle(&bundle).expect_err("missing sources must fail");
    assert!(matches!(
        err,
        IngestorBridgeError::MissingRequiredSource {
            source_kind: SnapshotSource::Moxfield,
        }
    ));
}

#[test]
fn incremental_diff_tracks_added_modified_removed_and_unchanged() {
    let mut prev = SnapshotState::new(SnapshotSource::MtgJson, "v1");
    prev.insert(SnapshotRecord::from_payload("A", b"alpha", 1));
    prev.insert(SnapshotRecord::from_payload("B", b"beta-v1", 2));
    prev.insert(SnapshotRecord::from_payload("C", b"gamma", 1));

    let mut next = SnapshotState::new(SnapshotSource::MtgJson, "v2");
    next.insert(SnapshotRecord::from_payload("A", b"alpha", 1));
    next.insert(SnapshotRecord::from_payload("B", b"beta-v2", 3));
    next.insert(SnapshotRecord::from_payload("D", b"delta", 2));

    let diff = diff_snapshots(&prev, &next).expect("same-source diff");
    assert_eq!(diff.added_keys, vec!["D".to_owned()]);
    assert_eq!(diff.removed_keys, vec!["C".to_owned()]);
    assert_eq!(diff.modified_records.len(), 1);
    assert_eq!(diff.modified_records[0].key, "B");
    assert_eq!(diff.modified_records[0].previous_card_count, 2);
    assert_eq!(diff.modified_records[0].next_card_count, 3);
    assert_eq!(diff.unchanged_count, 1);
    assert_eq!(diff.previous_card_count, 4);
    assert_eq!(diff.next_card_count, 6);
    assert_eq!(diff.card_count_delta, 2);
    assert!(diff.monotonic_passed);
    assert_eq!(diff.diff_sha256.len(), 64);
    enforce_monotonic_diff(&diff).expect("monotonic growth passes");
}

#[test]
fn incremental_diff_allows_equal_card_count_without_regression() {
    let mut prev = SnapshotState::new(SnapshotSource::Moxfield, "v1");
    prev.insert(SnapshotRecord::from_payload("deck-1", b"list-a", 100));

    let mut next = SnapshotState::new(SnapshotSource::Moxfield, "v2");
    next.insert(SnapshotRecord::from_payload("deck-1", b"list-b", 100));

    let diff = diff_snapshots_monotonic(&prev, &next).expect("equal card count allowed");
    assert_eq!(diff.modified_records.len(), 1);
    assert_eq!(diff.card_count_delta, 0);
    assert!(diff.monotonic_passed);
}

#[test]
fn monotonic_guard_fails_closed_on_card_count_regression() {
    let mut prev = SnapshotState::new(SnapshotSource::Archidekt, "v1");
    prev.insert(SnapshotRecord::from_payload("deck-1", b"one", 100));
    prev.insert(SnapshotRecord::from_payload("deck-2", b"two", 100));

    let mut next = SnapshotState::new(SnapshotSource::Archidekt, "v2");
    next.insert(SnapshotRecord::from_payload("deck-1", b"one", 100));

    let diff = diff_snapshots(&prev, &next).expect("raw diff reports regression");
    assert!(!diff.monotonic_passed);
    assert_eq!(diff.card_count_delta, -100);

    let err = diff_snapshots_monotonic(&prev, &next).expect_err("regression must fail closed");
    assert!(matches!(
        err,
        IngestorBridgeError::MonotonicCardRegression {
            source_kind: SnapshotSource::Archidekt,
            previous_cards: 200,
            next_cards: 100,
        }
    ));
}

#[test]
fn diff_rejects_mismatched_sources() {
    let prev = SnapshotState::new(SnapshotSource::Edhrec, "e1");
    let next = SnapshotState::new(SnapshotSource::XMage, "x1");
    let err = diff_snapshots(&prev, &next).expect_err("mismatched source must fail");
    assert!(matches!(
        err,
        IngestorBridgeError::SourceMismatch {
            expected: SnapshotSource::Edhrec,
            actual: SnapshotSource::XMage,
        }
    ));
}

#[test]
fn bundle_manifest_diff_classifies_all_transitions() {
    let prev = build_offline_bundle(
        "manifest-v1",
        vec![
            sample_input(SnapshotSource::MtgJson, "m1", br#"{"v":1}"#, 100),
            sample_input(SnapshotSource::Moxfield, "x1", br#"{"v":1}"#, 100),
            sample_input(SnapshotSource::Archidekt, "a1", br#"{"v":1}"#, 100),
        ],
    )
    .expect("prev bundle");

    let next = build_offline_bundle(
        "manifest-v2",
        vec![
            sample_input(SnapshotSource::MtgJson, "m1", br#"{"v":1}"#, 100),
            sample_input(SnapshotSource::Moxfield, "x2", br#"{"v":2}"#, 120),
            sample_input(SnapshotSource::Edhrec, "e1", br#"{"v":1}"#, 40),
        ],
    )
    .expect("next bundle");

    let deltas = diff_bundle_manifests(&prev, &next);
    assert_eq!(deltas.len(), 4);
    assert_eq!(deltas[0].source, SnapshotSource::MtgJson);
    assert_eq!(deltas[0].kind, BundleDeltaKind::Unchanged);
    assert_eq!(deltas[1].source, SnapshotSource::Moxfield);
    assert_eq!(deltas[1].kind, BundleDeltaKind::Modified);
    assert_eq!(deltas[1].card_count_delta, 20);
    assert_eq!(deltas[2].source, SnapshotSource::Archidekt);
    assert_eq!(deltas[2].kind, BundleDeltaKind::Removed);
    assert_eq!(deltas[2].card_count_delta, -100);
    assert_eq!(deltas[3].source, SnapshotSource::Edhrec);
    assert_eq!(deltas[3].kind, BundleDeltaKind::Added);
    assert_eq!(deltas[3].card_count_delta, 40);
}

#[test]
fn bridges_mtgjson_streaming_and_importer_parse() {
    let json = archetype_100_atomic_json();
    let streamed = stream_mtgjson_atomic_card_count(json.as_bytes()).expect("stream ok");
    let imported = parse_local_mtgjson_import(&json).expect("import ok");
    assert!(
        streamed >= 50,
        "expected >= 50 streamed archetype cards, got {streamed}"
    );
    assert_eq!(streamed, imported.cards.len());
}

#[test]
fn bundle_and_diff_are_order_independent_and_deterministic() {
    let (mut inputs_a, _) = five_source_inputs_and_payloads();
    let mut inputs_b = inputs_a.clone();
    inputs_a.reverse();
    inputs_b.rotate_left(2);

    let bundle_a = build_offline_bundle("det-bundle", inputs_a).expect("bundle a");
    let bundle_b = build_offline_bundle("det-bundle", inputs_b).expect("bundle b");
    assert_eq!(bundle_a, bundle_b);
    assert_eq!(bundle_a.bundle_sha256, bundle_b.bundle_sha256);

    let mut snap_a = SnapshotState::new(SnapshotSource::MtgJson, "s1");
    snap_a.insert(SnapshotRecord::from_payload("Z", b"z", 1));
    snap_a.insert(SnapshotRecord::from_payload("A", b"a", 1));

    let mut snap_b = SnapshotState::new(SnapshotSource::MtgJson, "s1");
    snap_b.insert(SnapshotRecord::from_payload("A", b"a", 1));
    snap_b.insert(SnapshotRecord::from_payload("Z", b"z", 1));

    assert_eq!(snap_a.aggregate_sha256(), snap_b.aggregate_sha256());
}

#[test]
fn showcase_report_passes_all_gates_and_is_deterministic() {
    let first = run_corpus_ingestor_bridge_showcase();
    let second = run_corpus_ingestor_bridge_showcase();
    assert_eq!(first, second);
    assert!(first.showcase_passed);
    assert_eq!(first.bundle.sources_present, 5);
    assert_eq!(first.gates.passed_checks, first.gates.total_checks);
    assert!(first.gates.all_five_sources_verified);
    assert!(first.gates.tamper_and_network_rejected);
    assert!(first.gates.regression_rejected);
    assert!(first.bridged_metrics.mtgjson_stream_cards > 0);
    assert!(first.bridged_metrics.committed_ratchet_target_cards > 0);
    assert_eq!(
        first.bridged_metrics.bulk_campaign_cards,
        first.bridged_metrics.mtgjson_stream_cards
    );
    assert!(first.bridged_metrics.bulk_ratchet_passed);
    assert_eq!(first.bridged_metrics.judge_scenarios_available, 20);
}

#[test]
fn showcase_json_roundtrips_cleanly() {
    let json = run_corpus_ingestor_bridge_showcase_json();
    let decoded: CorpusIngestorBridgeReport =
        serde_json::from_str(&json).expect("valid showcase json");
    let direct = run_corpus_ingestor_bridge_showcase();
    assert_eq!(decoded, direct);
}
