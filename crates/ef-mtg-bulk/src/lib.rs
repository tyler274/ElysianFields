//! Chunked bulk MTGJSON `AtomicCards` campaign runner, benchmark corpus, and coverage ratchet.

#![forbid(unsafe_code)]

pub mod benchmark_corpus;
pub mod bulk_catalog_index_and_chunk_bounds;
pub mod campaign;

use ef_mtg_importer::ImporterError;
use ef_mtg_oracle::OracleError;
use thiserror::Error;

pub use benchmark_corpus::{archetype_100_atomic_json, generate_synthetic_scale_corpus};
pub use bulk_catalog_index_and_chunk_bounds::{
    BULK_BOUNDS_KANI_HARNESS_COUNT, BulkBoundsError, BulkChunkAccounting, BulkChunkDisposition,
    BulkChunkSlice, DEFAULT_BULK_CHUNK_SIZE, MAX_BULK_CHUNK_SIZE, MIN_BULK_CHUNK_SIZE,
    clamp_bulk_chunk_size_pure, slice_bulk_catalog_chunk_pure, slice_chunk_checked_pure,
};
pub use campaign::{
    BatchProgress, BulkImportConfig, BulkSwarmCampaignReport, CoverageRatchetBaseline,
    manual_swarm_pct, run_bulk_atomic_campaign,
};

/// Typed errors surfaced by bulk import parsing, configuration, and ratchet verification.
#[derive(Debug, Error)]
pub enum BulkImporterError {
    /// Underlying set importer failure.
    #[error("importer error: {0}")]
    Importer(#[from] ImporterError),
    /// Underlying Oracle compiler or `AtomicCards` ingestion failure.
    #[error("oracle error: {0}")]
    Oracle(#[from] OracleError),
    /// JSON serialization or deserialization failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// Invalid bulk campaign configuration.
    #[error("invalid bulk import configuration: {reason}")]
    InvalidConfig {
        /// Reason the configuration was rejected.
        reason: String,
    },
    /// Monotonic coverage ratchet failed closed with one or more violations.
    #[error("coverage ratchet failed: {}", violations.join("; "))]
    RatchetViolation {
        /// Ordered list of ratchet violation diagnostics.
        violations: Vec<String>,
    },
}

/// Converts a failed [`BulkSwarmCampaignReport`] ratchet check into a fail-closed error.
pub fn enforce_ratchet(report: &BulkSwarmCampaignReport) -> Result<(), BulkImporterError> {
    if report.ratchet_passed {
        Ok(())
    } else {
        Err(BulkImporterError::RatchetViolation {
            violations: report.ratchet_violations.clone(),
        })
    }
}
