//! Typed error surface for the offline corpus ingestor bridge.

use ef_mtg_bulk::BulkImporterError;
use ef_mtg_catalog_scale::CatalogScaleError;
use ef_mtg_corpus::CorpusError;
use ef_mtg_importer::ImporterError;
use thiserror::Error;

use crate::bundle::SnapshotSource;

/// Typed errors emitted while building, verifying, or diffing offline corpus bundles.
#[derive(Debug, Error)]
pub enum IngestorBridgeError {
    /// Bundle identifier was empty or whitespace-only.
    #[error("bundle id must not be empty")]
    EmptyBundleId,

    /// Bundle builder received zero local snapshots.
    #[error("offline corpus bundle requires at least one snapshot")]
    EmptySourceList,

    /// Two snapshots claimed the same canonical source inside one bundle.
    #[error("duplicate snapshot source `{source_kind}` in bundle")]
    DuplicateSource {
        /// Duplicated snapshot source.
        source_kind: SnapshotSource,
    },

    /// A required canonical source was absent during a complete 5-source verification.
    #[error("missing required snapshot source `{source_kind}`")]
    MissingRequiredSource {
        /// Missing canonical source.
        source_kind: SnapshotSource,
    },

    /// Snapshot locator used a network URI scheme in an offline-only pipeline.
    #[error("network URI rejected for offline source `{source_kind}`: `{uri}`")]
    NetworkUriRejected {
        /// Snapshot source declaring the rejected locator.
        source_kind: SnapshotSource,
        /// Rejected network URI string.
        uri: String,
    },

    /// Snapshot payload contained zero bytes.
    #[error("snapshot payload for source `{source_kind}` must not be empty")]
    EmptyPayload {
        /// Snapshot source with an empty payload.
        source_kind: SnapshotSource,
    },

    /// Snapshot payload was absent when re-verifying bundle integrity.
    #[error("missing payload bytes while verifying source `{source_kind}`")]
    MissingPayload {
        /// Snapshot source whose payload bytes were omitted.
        source_kind: SnapshotSource,
    },

    /// Expected SHA-256 hex digest was malformed (must be 64 lowercase hex characters).
    #[error("invalid SHA-256 hex digest for source `{source_kind}`: `{digest}`")]
    DigestFormatInvalid {
        /// Snapshot source declaring the malformed digest.
        source_kind: SnapshotSource,
        /// Rejected digest text.
        digest: String,
    },

    /// SHA-256 verification failed closed due to payload tampering or corruption.
    #[error(
        "SHA-256 digest mismatch for source `{source_kind}`: expected `{expected}`, got `{actual}`"
    )]
    DigestMismatch {
        /// Snapshot source failing integrity verification.
        source_kind: SnapshotSource,
        /// Expected SHA-256 digest recorded in the input or manifest.
        expected: String,
        /// Actual SHA-256 digest computed from the snapshot payload.
        actual: String,
    },

    /// Snapshot byte length did not match the recorded manifest entry.
    #[error(
        "byte length mismatch for source `{source_kind}`: expected {expected} bytes, got {actual} bytes"
    )]
    ByteLengthMismatch {
        /// Snapshot source failing byte-length verification.
        source_kind: SnapshotSource,
        /// Expected byte length from the manifest.
        expected: u64,
        /// Actual payload byte length.
        actual: u64,
    },

    /// Bundle-level SHA-256 digest did not match the canonical recomputed manifest hash.
    #[error("bundle SHA-256 mismatch: expected `{expected}`, got `{actual}`")]
    BundleDigestMismatch {
        /// Expected bundle SHA-256 stored in the manifest.
        expected: String,
        /// Recomputed bundle SHA-256 derived from manifest entries.
        actual: String,
    },

    /// Incremental diff attempted to compare snapshots from different canonical sources.
    #[error("snapshot source mismatch during diff: expected `{expected}`, got `{actual}`")]
    SourceMismatch {
        /// Source of the baseline snapshot.
        expected: SnapshotSource,
        /// Source of the candidate snapshot.
        actual: SnapshotSource,
    },

    /// Candidate snapshot reduced total card coverage relative to the baseline snapshot.
    #[error(
        "monotonic card-count regression for source `{source_kind}`: {previous_cards} -> {next_cards}"
    )]
    MonotonicCardRegression {
        /// Source that regressed.
        source_kind: SnapshotSource,
        /// Baseline card count.
        previous_cards: usize,
        /// Candidate card count (strictly smaller than `previous_cards`).
        next_cards: usize,
    },

    /// Streaming catalog scale failure from `ef-mtg-catalog-scale`.
    #[error("catalog scale error: {0}")]
    CatalogScale(#[from] CatalogScaleError),

    /// Bulk campaign or ratchet failure from `ef-mtg-bulk`.
    #[error("bulk importer error: {0}")]
    BulkImporter(#[from] BulkImporterError),

    /// Format parsing failure from `ef-mtg-importer`.
    #[error("importer error: {0}")]
    Importer(#[from] ImporterError),

    /// Corpus verification failure from `ef-mtg-corpus`.
    #[error("corpus error: {0}")]
    Corpus(#[from] CorpusError),

    /// JSON serialization or deserialization failure.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}
