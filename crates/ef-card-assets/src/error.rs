//! Typed errors for headless card asset generation and validation.

use ef_asset_pipeline::AssetPipelineError;
use thiserror::Error;

/// Unified error type emitted by `ef-card-assets`.
#[derive(Debug, Error)]
pub enum CardAssetError {
    /// A card asset input failed structural validation.
    #[error("invalid card input '{card_id}': {reason}")]
    InvalidInput {
        /// Raw or sanitized card identifier.
        card_id: String,
        /// Explanation of the validation failure.
        reason: String,
    },
    /// Build configuration contained unsupported parameters.
    #[error("invalid card asset build config: {reason}")]
    InvalidConfig {
        /// Explanation of the invalid setting.
        reason: String,
    },
    /// Raw RGBA pixel buffer dimensions did not match the requested image size.
    #[error(
        "invalid RGBA buffer for {width}x{height}: expected {expected_len} bytes, got {actual_len}"
    )]
    InvalidImageBuffer {
        /// Requested image width in pixels.
        width: u32,
        /// Requested image height in pixels.
        height: u32,
        /// Required byte length (`width * height * 4`).
        expected_len: usize,
        /// Supplied byte length.
        actual_len: usize,
    },
    /// Audio synthesis configuration was invalid.
    #[error("invalid audio synthesis config: {reason}")]
    InvalidAudioConfig {
        /// Explanation of the audio configuration failure.
        reason: String,
    },
    /// Underlying `ef-asset-pipeline` atlas or Craft-plan error.
    #[error(transparent)]
    AssetPipeline(#[from] AssetPipelineError),
    /// Generated humanoid summon rig failed `ef_asset_pipeline::validate_mesh_rig`.
    #[error("mesh rig validation failed for '{card_id}' with {issues} issue(s): {summary}")]
    MeshRigValidation {
        /// Sanitized card identifier.
        card_id: String,
        /// Total issue count reported by `validate_mesh_rig`.
        issues: usize,
        /// Condensed diagnostic summary.
        summary: String,
    },
    /// Generated material or hosiery sidecar failed `ef_asset_pipeline::validate_material_manifest`.
    #[error("material validation failed for '{card_id}' with {issues} issue(s): {summary}")]
    MaterialValidation {
        /// Sanitized card identifier.
        card_id: String,
        /// Total issue count reported by `validate_material_manifest`.
        issues: usize,
        /// Condensed diagnostic summary.
        summary: String,
    },
    /// Set audio graph failed `ef_asset_pipeline::validate_audio_graph`.
    #[error("audio graph validation failed with {issues} issue(s): {summary}")]
    AudioValidation {
        /// Total issue count reported by `validate_audio_graph`.
        issues: usize,
        /// Stem IDs blocked by the commercial licensing gate, if any.
        blocked_commercial_stems: Vec<String>,
        /// Condensed diagnostic summary.
        summary: String,
    },
    /// JSON serialization failure while writing sidecars or manifests.
    #[error("failed to serialize {context}: {source}")]
    Serialization {
        /// Artifact or manifest label.
        context: String,
        /// Underlying serializer error.
        #[source]
        source: serde_json::Error,
    },
    /// Filesystem I/O failure while creating directories or writing assets.
    #[error("filesystem error at '{path}': {source}")]
    Io {
        /// Logical or relative path string involved in the failure.
        path: String,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },
}
