//! Chunked bulk MTGJSON `AtomicCards` campaign runner, benchmark corpus, and coverage ratchet.

pub mod benchmark_corpus;
pub mod campaign;

use ef_mtg_importer::ImporterError;
use ef_mtg_oracle::OracleError;
use thiserror::Error;

pub use benchmark_corpus::{archetype_100_atomic_json, generate_synthetic_scale_corpus};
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
