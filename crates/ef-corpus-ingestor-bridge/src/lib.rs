//! Offline ingestor bridge converting local MTGJSON/Moxfield/Archidekt/EDHREC/XMage
//! snapshots into deterministic SHA-256 test bundles with incremental diffing and
//! fail-closed monotonic card-count guards.
//!
//! Bridges `ef-mtg-catalog-scale`, `ef-mtg-importer`, `ef-mtg-bulk`, and `ef-mtg-corpus`
//! with `#![forbid(unsafe_code)]`, zero network calls, zero new external crates, and
//! full `wasm32` compatibility.

#![forbid(unsafe_code)]

pub mod bundle;
pub mod diff;
pub mod error;
pub mod report;

pub use bundle::{
    BUNDLE_SCHEMA_VERSION, LocalSnapshotInput, OfflineCorpusBundle, SnapshotManifestEntry,
    SnapshotSource, build_offline_bundle, compute_bundle_sha256, parse_local_mtgjson_import,
    stream_mtgjson_atomic_card_count, validate_offline_locator, validate_sha256_hex,
    verify_bundle_integrity, verify_complete_five_source_bundle,
};
pub use diff::{
    BundleDeltaKind, ModifiedRecord, SnapshotDiffReport, SnapshotRecord, SnapshotState,
    SourceBundleDelta, diff_bundle_manifests, diff_snapshots, diff_snapshots_monotonic,
    enforce_monotonic_diff,
};
pub use error::IngestorBridgeError;
pub use report::{
    BridgeVerificationGates, BridgedCrateMetrics, CorpusIngestorBridgeReport,
    run_corpus_ingestor_bridge_showcase, run_corpus_ingestor_bridge_showcase_json,
};
