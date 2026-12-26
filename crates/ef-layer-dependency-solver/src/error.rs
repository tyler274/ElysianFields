//! Typed errors returned by the CR 613 layer and dependency solver.

use thiserror::Error;

/// Errors emitted while validating inputs or serializing solver reports.
#[derive(Debug, Error)]
pub enum LayerSolverError {
    /// Two continuous effects share the same unique `effect_id`.
    #[error("duplicate effect_id {effect_id} detected in solver input")]
    DuplicateEffectId {
        /// Conflicting effect identifier.
        effect_id: u64,
    },
    /// Two game objects share the same unique `object_id`.
    #[error("duplicate object_id {object_id} detected in board state")]
    DuplicateObjectId {
        /// Conflicting object identifier.
        object_id: u64,
    },
    /// JSON serialization failed while producing a showcase report.
    #[error("failed to serialize layer solver report: {0}")]
    Serialization(#[from] serde_json::Error),
}
