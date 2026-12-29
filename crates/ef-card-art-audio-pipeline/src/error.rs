//! Typed errors for the offline card art, audio, material, and LFS pipeline.

use thiserror::Error;

/// Errors emitted while indexing offline assets, binding materials, routing audio cues,
/// or generating Git-LFS pointer manifests.
#[derive(Debug, Error)]
pub enum AssetPipelineError {
    /// Required offline asset was not present in the local mirror during fail-closed resolution.
    #[error(
        "missing offline asset `{asset_id}` (expected sha256={expected_sha256}, mirror_path={mirror_path})"
    )]
    MissingOfflineAsset {
        /// Logical asset identifier.
        asset_id: String,
        /// Expected SHA-256 hex digest, or `"unspecified"` when none was supplied.
        expected_sha256: String,
        /// Expected mirror path relative to mirror root.
        mirror_path: String,
    },

    /// A supplied SHA-256 digest was not 64 lowercase hexadecimal ASCII characters.
    #[error("invalid sha256 digest for asset `{asset_id}`: `{value}`")]
    InvalidSha256 {
        /// Logical asset identifier.
        asset_id: String,
        /// Rejected digest string.
        value: String,
    },

    /// Actual asset bytes did not match the declared SHA-256 digest.
    #[error("sha256 mismatch for asset `{asset_id}`: expected `{expected}`, got `{actual}`")]
    Sha256Mismatch {
        /// Logical asset identifier.
        asset_id: String,
        /// Declared digest.
        expected: String,
        /// Computed digest.
        actual: String,
    },

    /// A logical or mirror path contained traversal segments or illegal characters.
    #[error("invalid asset path `{path}`: {reason}")]
    InvalidPath {
        /// Rejected path string.
        path: String,
        /// Reason for rejection.
        reason: String,
    },

    /// Duplicate asset identifier registered inside a mirror manifest.
    #[error("duplicate asset entry `{asset_id}` in local mirror manifest")]
    DuplicateAssetEntry {
        /// Conflicting logical asset identifier.
        asset_id: String,
    },

    /// A non-commercial cloned voice cue failed closed under `DistributionProfile::Commercial`.
    #[error("commercial voice gate blocked cue `{cue_id}` (speaker `{speaker}`): {reason}")]
    CommercialVoiceBlocked {
        /// Voice cue identifier.
        cue_id: String,
        /// Speaker identifier.
        speaker: String,
        /// Explanation of missing fallback metadata.
        reason: String,
    },

    /// Boss phase transition did not advance to a valid target phase.
    #[error("invalid boss phase transition from phase {from_phase} to phase {to_phase}")]
    InvalidPhaseTransition {
        /// Source boss phase number.
        from_phase: u8,
        /// Target boss phase number.
        to_phase: u8,
    },

    /// JSON serialization or deserialization error.
    #[error("serialization failure in {context}: {source}")]
    Serialization {
        /// Operation label.
        context: &'static str,
        /// Underlying `serde_json` error.
        #[source]
        source: serde_json::Error,
    },
}
