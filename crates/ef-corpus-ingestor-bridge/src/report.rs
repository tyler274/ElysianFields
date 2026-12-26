//! Deterministic showcase uniting all four bridged corpus crates.

use std::collections::BTreeMap;

use ef_mtg_bulk::{
    BulkImportConfig, CoverageRatchetBaseline, archetype_100_atomic_json, enforce_ratchet,
    run_bulk_atomic_campaign,
};
use ef_mtg_catalog_scale::load_committed_ratchet;
use ef_mtg_corpus::{all_judge_scenarios, fnv1a_64};
use ef_mtg_importer::sha256_hex;
use serde::{Deserialize, Serialize};

use crate::bundle::{
    LocalSnapshotInput, OfflineCorpusBundle, SnapshotSource, build_offline_bundle,
    parse_local_mtgjson_import, stream_mtgjson_atomic_card_count, verify_bundle_integrity,
    verify_complete_five_source_bundle,
};
use crate::diff::{SnapshotDiffReport, SnapshotRecord, SnapshotState, diff_snapshots_monotonic};
use crate::error::IngestorBridgeError;

const SHOWCASE_MOXFIELD_SNAPSHOT: &[u8] =
    br#"{"source":"moxfield","decks":[{"id":"mox-01","commander":"Atraxa","cards":100}]}"#;
const SHOWCASE_ARCHIDEKT_SNAPSHOT: &[u8] =
    br#"{"source":"archidekt","decks":[{"id":"arc-01","commander":"Kinnan","cards":100}]}"#;
const SHOWCASE_EDHREC_SNAPSHOT: &[u8] =
    br#"{"source":"edhrec","commanders":[{"slug":"atraxa-praetors-voice","staples":40}]}"#;
const SHOWCASE_XMAGE_SNAPSHOT: &[u8] =
    br#"{"source":"xmage","logs":[{"id":"xmage-01","oracle_cases":20}]}"#;

/// Fail-closed verification outcomes recorded during the bridge showcase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeVerificationGates {
    /// Total number of safety checks executed (`6`).
    pub total_checks: usize,
    /// Number of safety checks that passed.
    pub passed_checks: usize,
    /// All five canonical sources were present and SHA-256-verified.
    pub all_five_sources_verified: bool,
    /// Tampered payload and `https://` network URI were rejected fail-closed.
    pub tamper_and_network_rejected: bool,
    /// Card-count regression was rejected fail-closed.
    pub regression_rejected: bool,
}

/// Metrics linking `ef-mtg-catalog-scale`, `ef-mtg-bulk`, and `ef-mtg-corpus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgedCrateMetrics {
    /// Cards streamed from the local MTGJSON `AtomicCards.json` fixture via `ef-mtg-catalog-scale`.
    pub mtgjson_stream_cards: usize,
    /// Committed workspace scale target read from `ef-mtg-catalog-scale::load_committed_ratchet`.
    pub committed_ratchet_target_cards: usize,
    /// Total cards processed by `ef-mtg-bulk::run_bulk_atomic_campaign`.
    pub bulk_campaign_cards: usize,
    /// Cards classified as `AutoComplete` during the bulk campaign.
    pub bulk_auto_complete_cards: usize,
    /// Deterministic FNV-1a fingerprint from `ef-mtg-bulk`.
    pub bulk_campaign_hash: u64,
    /// Deterministic FNV-1a fingerprint from `ef-mtg-corpus::fnv1a_64` over the bundle digest.
    pub corpus_bridge_hash: u64,
    /// Number of registered Judge Scenarios exposed by `ef-mtg-corpus`.
    pub judge_scenarios_available: usize,
    /// Whether the bulk campaign ratchet check passed fail-closed.
    pub bulk_ratchet_passed: bool,
}

/// End-to-end deterministic report returned by [`run_corpus_ingestor_bridge_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusIngestorBridgeReport {
    /// Sealed 5-source offline corpus manifest.
    pub bundle: OfflineCorpusBundle,
    /// Incremental snapshot diff demonstrating added/modified records with zero regression.
    pub diff_summary: SnapshotDiffReport,
    /// Fail-closed gate checks exercised by the showcase.
    pub gates: BridgeVerificationGates,
    /// Cross-crate telemetry from `ef-mtg-catalog-scale`, `ef-mtg-bulk`, and `ef-mtg-corpus`.
    pub bridged_metrics: BridgedCrateMetrics,
    /// Overall showcase status (`true` iff every gate and bridged metric check passed).
    pub showcase_passed: bool,
}

/// Executes the deterministic offline corpus ingestor bridge showcase across all four crates.
#[must_use]
pub fn run_corpus_ingestor_bridge_showcase() -> CorpusIngestorBridgeReport {
    let mtgjson_json = archetype_100_atomic_json();
    let mtgjson_bytes = mtgjson_json.as_bytes().to_vec();
    let mtgjson_stream_cards = stream_mtgjson_atomic_card_count(&mtgjson_bytes).unwrap_or(0);

    let committed_ratchet_target_cards = load_committed_ratchet()
        .map(|ratchet| ratchet.total_cards_audited)
        .unwrap_or(0);

    let (bulk_campaign_cards, bulk_auto_complete_cards, bulk_campaign_hash, bulk_ratchet_passed) =
        match parse_local_mtgjson_import(&mtgjson_json) {
            Ok(import) => {
                let cfg = BulkImportConfig {
                    batch_size: 25,
                    lane_count: 4,
                    cr_rules_enabled: false,
                };
                let baseline = CoverageRatchetBaseline {
                    min_avg_ir_coverage_pct: 0.0,
                    min_auto_synthesis_pct: 0.0,
                    max_manual_swarm_pct: 100.0,
                };
                let campaign = run_bulk_atomic_campaign(&import, &cfg, &baseline, None);
                let passed = enforce_ratchet(&campaign).is_ok();
                (
                    campaign.total_cards,
                    campaign.auto_complete_count,
                    campaign.campaign_hash,
                    passed,
                )
            }
            Err(_) => (0, 0, 0, false),
        };

    let judge_scenarios_available = all_judge_scenarios().len();

    let inputs = vec![
        LocalSnapshotInput {
            source: SnapshotSource::MtgJson,
            snapshot_id: "mtgjson-atomic-v5-local".to_owned(),
            local_path: "offline/snapshots/mtgjson/AtomicCards.json".to_owned(),
            payload: mtgjson_bytes.clone(),
            expected_sha256: Some(sha256_hex(&mtgjson_bytes)),
            record_count: mtgjson_stream_cards,
            card_count: mtgjson_stream_cards,
        },
        LocalSnapshotInput {
            source: SnapshotSource::Moxfield,
            snapshot_id: "moxfield-local-2026-12".to_owned(),
            local_path: "offline/snapshots/moxfield/commander_decks.json".to_owned(),
            payload: SHOWCASE_MOXFIELD_SNAPSHOT.to_vec(),
            expected_sha256: Some(sha256_hex(SHOWCASE_MOXFIELD_SNAPSHOT)),
            record_count: 1,
            card_count: 100,
        },
        LocalSnapshotInput {
            source: SnapshotSource::Archidekt,
            snapshot_id: "archidekt-local-2026-12".to_owned(),
            local_path: "offline/snapshots/archidekt/commander_decks.json".to_owned(),
            payload: SHOWCASE_ARCHIDEKT_SNAPSHOT.to_vec(),
            expected_sha256: Some(sha256_hex(SHOWCASE_ARCHIDEKT_SNAPSHOT)),
            record_count: 1,
            card_count: 100,
        },
        LocalSnapshotInput {
            source: SnapshotSource::Edhrec,
            snapshot_id: "edhrec-local-2026-12".to_owned(),
            local_path: "offline/snapshots/edhrec/staples.json".to_owned(),
            payload: SHOWCASE_EDHREC_SNAPSHOT.to_vec(),
            expected_sha256: Some(sha256_hex(SHOWCASE_EDHREC_SNAPSHOT)),
            record_count: 1,
            card_count: 40,
        },
        LocalSnapshotInput {
            source: SnapshotSource::XMage,
            snapshot_id: "xmage-local-2026-12".to_owned(),
            local_path: "offline/snapshots/xmage/oracle_logs.json".to_owned(),
            payload: SHOWCASE_XMAGE_SNAPSHOT.to_vec(),
            expected_sha256: Some(sha256_hex(SHOWCASE_XMAGE_SNAPSHOT)),
            record_count: 1,
            card_count: judge_scenarios_available,
        },
    ];

    let bundle = build_offline_bundle("g45-offline-corpus-showcase-v1", inputs).unwrap_or(
        OfflineCorpusBundle {
            schema_version: 1,
            bundle_id: "error".to_owned(),
            sources_present: 0,
            total_bytes: 0,
            total_records: 0,
            total_cards: 0,
            entries: Vec::new(),
            bundle_sha256: String::new(),
            offline_only: true,
        },
    );

    let mut payloads = BTreeMap::new();
    let _ = payloads.insert(SnapshotSource::MtgJson, mtgjson_bytes);
    let _ = payloads.insert(
        SnapshotSource::Moxfield,
        SHOWCASE_MOXFIELD_SNAPSHOT.to_vec(),
    );
    let _ = payloads.insert(
        SnapshotSource::Archidekt,
        SHOWCASE_ARCHIDEKT_SNAPSHOT.to_vec(),
    );
    let _ = payloads.insert(SnapshotSource::Edhrec, SHOWCASE_EDHREC_SNAPSHOT.to_vec());
    let _ = payloads.insert(SnapshotSource::XMage, SHOWCASE_XMAGE_SNAPSHOT.to_vec());

    let five_sources_ok = verify_complete_five_source_bundle(&bundle).is_ok();
    let integrity_ok = verify_bundle_integrity(&bundle, &payloads).is_ok();
    let all_five_sources_verified = five_sources_ok && integrity_ok;

    let mut tampered = payloads;
    if let Some(bytes) = tampered.get_mut(&SnapshotSource::Moxfield) {
        bytes[0] ^= 0x01;
    }
    let tamper_rejected = matches!(
        verify_bundle_integrity(&bundle, &tampered),
        Err(IngestorBridgeError::DigestMismatch { .. })
    );

    let network_rejected = matches!(
        build_offline_bundle(
            "network-probe",
            vec![LocalSnapshotInput {
                source: SnapshotSource::MtgJson,
                snapshot_id: "remote".to_owned(),
                local_path: "https://example.invalid/AtomicCards.json".to_owned(),
                payload: b"{}".to_vec(),
                expected_sha256: None,
                record_count: 1,
                card_count: 1,
            }],
        ),
        Err(IngestorBridgeError::NetworkUriRejected { .. })
    );

    let (diff_summary, regression_rejected) = build_showcase_diff_and_regression_probe();
    let corpus_bridge_hash = fnv1a_64(bundle.bundle_sha256.as_bytes());

    let checks = [
        all_five_sources_verified,
        tamper_rejected,
        network_rejected,
        diff_summary.monotonic_passed,
        regression_rejected,
        bulk_ratchet_passed && mtgjson_stream_cards > 0 && committed_ratchet_target_cards > 0,
    ];
    let passed_checks = checks.iter().filter(|&&flag| flag).count();
    let total_checks = checks.len();
    let showcase_passed = passed_checks == total_checks;

    CorpusIngestorBridgeReport {
        bundle,
        diff_summary,
        gates: BridgeVerificationGates {
            total_checks,
            passed_checks,
            all_five_sources_verified,
            tamper_and_network_rejected: tamper_rejected && network_rejected,
            regression_rejected,
        },
        bridged_metrics: BridgedCrateMetrics {
            mtgjson_stream_cards,
            committed_ratchet_target_cards,
            bulk_campaign_cards,
            bulk_auto_complete_cards,
            bulk_campaign_hash,
            corpus_bridge_hash,
            judge_scenarios_available,
            bulk_ratchet_passed,
        },
        showcase_passed,
    }
}

/// Serializes [`run_corpus_ingestor_bridge_showcase`] as deterministic pretty-printed JSON.
#[must_use]
pub fn run_corpus_ingestor_bridge_showcase_json() -> String {
    let report = run_corpus_ingestor_bridge_showcase();
    serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_owned())
}

fn build_showcase_diff_and_regression_probe() -> (SnapshotDiffReport, bool) {
    let mut prev = SnapshotState::new(SnapshotSource::MtgJson, "snap-v1");
    prev.insert(SnapshotRecord::from_payload(
        "Lightning Bolt",
        b"Deal 3 damage to any target.",
        1,
    ));
    prev.insert(SnapshotRecord::from_payload(
        "Counterspell",
        b"Counter target spell.",
        1,
    ));
    prev.insert(SnapshotRecord::from_payload(
        "Sol Ring",
        b"Tap: Add {C}{C}.",
        1,
    ));

    let mut next = SnapshotState::new(SnapshotSource::MtgJson, "snap-v2");
    next.insert(SnapshotRecord::from_payload(
        "Lightning Bolt",
        b"Deal 3 damage to any target. (oracle refresh)",
        1,
    ));
    next.insert(SnapshotRecord::from_payload(
        "Counterspell",
        b"Counter target spell.",
        1,
    ));
    next.insert(SnapshotRecord::from_payload(
        "Sol Ring",
        b"Tap: Add {C}{C}.",
        1,
    ));
    next.insert(SnapshotRecord::from_payload(
        "Swords to Plowshares",
        b"Exile target creature.",
        1,
    ));

    let diff_summary = diff_snapshots_monotonic(&prev, &next).unwrap_or(SnapshotDiffReport {
        source: SnapshotSource::MtgJson,
        previous_snapshot_id: "snap-v1".to_owned(),
        next_snapshot_id: "snap-v2".to_owned(),
        added_keys: Vec::new(),
        modified_records: Vec::new(),
        removed_keys: Vec::new(),
        unchanged_count: 0,
        previous_card_count: 0,
        next_card_count: 0,
        card_count_delta: 0,
        monotonic_passed: false,
        diff_sha256: String::new(),
    });

    let mut shrunk = SnapshotState::new(SnapshotSource::MtgJson, "snap-regressed");
    shrunk.insert(SnapshotRecord::from_payload(
        "Lightning Bolt",
        b"Deal 3 damage to any target.",
        1,
    ));

    let regression_rejected = matches!(
        diff_snapshots_monotonic(&prev, &shrunk),
        Err(IngestorBridgeError::MonotonicCardRegression { .. })
    );

    (diff_summary, regression_rejected)
}
