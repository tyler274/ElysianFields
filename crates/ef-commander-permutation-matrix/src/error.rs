//! Typed errors emitted by the Commander permutation matrix crate.

use thiserror::Error;

/// Failure modes for permutation generation, oracle parity verification, bridge validation,
/// and monotonic ratchet enforcement.
#[derive(Debug, Error)]
pub enum PermutationMatrixError {
    /// Serialized JSON failed to parse or emit.
    #[error("json serialization error: {0}")]
    Json(#[from] serde_json::Error),

    /// A ratchet configuration violated schema or invariant constraints.
    #[error("invalid permutation corpus ratchet: {reason}")]
    InvalidRatchet {
        /// Human-readable reason explaining the invalid ratchet value.
        reason: String,
    },

    /// Measured permutation coverage or parity regressed below the monotonic ratchet floor.
    #[error("permutation corpus ratchet regression: {violations:?}")]
    RatchetRegression {
        /// Ordered list of failed monotonic checks.
        violations: Vec<String>,
    },

    /// A `t=2` or targeted `t=3` interaction case violated structural invariants.
    #[error("invalid permutation case `{case_id}`: {reason}")]
    InvalidCase {
        /// Identifier of the offending case.
        case_id: String,
        /// Human-readable explanation.
        reason: String,
    },

    /// An external corpus or oracle anchor payload failed schema/contract validation.
    #[error("invalid bridge anchor `{source_name}`: {reason}")]
    InvalidBridgeAnchor {
        /// Name of the bridged crate or payload.
        source_name: String,
        /// Human-readable explanation.
        reason: String,
    },
}
