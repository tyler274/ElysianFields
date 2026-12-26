//! Typed fail-closed error surface for the full-card Commander corpus crate.

use ef_mtg_full_rules_audit::RulesAuditError;
use thiserror::Error;

/// Top-level typed error returned by `ef-commander-full-corpus` operations.
#[derive(Debug, Error)]
pub enum FullCorpusError {
    /// Catalog input contained zero cards and could not form any pods.
    #[error("catalog is empty; cannot generate Commander set-cover pods")]
    EmptyCatalog,
    /// Invalid set-cover or pod configuration parameter.
    #[error("invalid Commander pod configuration: {reason}")]
    InvalidPodConfig {
        /// Human-readable configuration defect.
        reason: String,
    },
    /// Invalid ratchet schema or threshold value.
    #[error("invalid Commander corpus ratchet: {reason}")]
    InvalidRatchet {
        /// Human-readable validation diagnostic.
        reason: String,
    },
    /// Fail-closed monotonic coverage ratchet regression.
    #[error("Commander corpus ratchet regression: {}", violations.join("; "))]
    RatchetRegression {
        /// Ordered list of failed monotonic checks.
        violations: Vec<String>,
    },
    /// One or more cards could not be placed into a legal Commander pod.
    #[error("set cover left {uncovered_count} uncovered card(s) (samples: {})", sample_names.join(", "))]
    UncoveredCards {
        /// Total cards that remained uncovered.
        uncovered_count: usize,
        /// Deterministically ordered sample of uncovered card names.
        sample_names: Vec<String>,
    },
    /// Underlying JSON serialization or deserialization failure.
    #[error("Commander corpus JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// Underlying Comprehensive Rules audit failure.
    #[error("rules audit error: {0}")]
    RulesAudit(#[from] RulesAuditError),
}
