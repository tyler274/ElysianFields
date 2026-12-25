//! Asset validation, packing, and Craft-suite planning errors.

use thiserror::Error;

/// Unified error type returned by fallible `ef-asset-pipeline` operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AssetPipelineError {
    /// Atlas packing configuration or rectangle inputs were invalid.
    #[error("invalid atlas configuration: {0}")]
    InvalidAtlasConfig(String),
    /// A rectangle (including padding) could not fit inside the maximum PoT canvas.
    #[error("atlas overflow: {reason}")]
    AtlasOverflow {
        /// Diagnostic description of the packing overflow.
        reason: String,
    },
    /// A logical relative asset path or identifier failed safety validation.
    #[error("invalid logical asset key '{key}': {reason}")]
    InvalidAssetKey {
        /// Rejected logical key or identifier.
        key: String,
        /// Reason the key was rejected.
        reason: String,
    },
    /// A Craft-suite job request contained invalid metadata or parameters.
    #[error("invalid craft job request '{job_id}': {reason}")]
    InvalidCraftRequest {
        /// Job identifier supplied by the caller.
        job_id: String,
        /// Reason the request was rejected.
        reason: String,
    },
}
