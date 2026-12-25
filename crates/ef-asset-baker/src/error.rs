//! Typed error definitions for `ef-asset-baker`.

use ef_asset_pipeline::AssetPipelineError;
use ef_card_assets::CardAssetError;
use ef_rig_anim::RigAnimError;
use thiserror::Error;

/// Unified error type emitted by production asset baking pipelines.
#[derive(Debug, Error)]
pub enum AssetBakerError {
    /// Bake configuration or input parameters failed validation.
    #[error("invalid asset bake config: {reason}")]
    InvalidConfig {
        /// Explanation of the invalid setting.
        reason: String,
    },
    /// Error from headless `ef-card-assets` encoding or generation helpers.
    #[error(transparent)]
    CardAsset(#[from] CardAssetError),
    /// Error from `ef-asset-pipeline` planning or validation helpers.
    #[error(transparent)]
    AssetPipeline(#[from] AssetPipelineError),
    /// Error from `ef-rig-anim` skeleton validation or FK evaluation.
    #[error(transparent)]
    RigAnim(#[from] RigAnimError),
    /// Generated 19-bone VRM summon rig failed `validate_mesh_rig`.
    #[error("mesh rig validation failed for '{card_id}' with {issues} issue(s): {summary}")]
    MeshRigValidation {
        /// Sanitized card identifier.
        card_id: String,
        /// Number of validation findings.
        issues: usize,
        /// Condensed diagnostic summary.
        summary: String,
    },
    /// Generated material or hosiery sidecar failed `validate_material_manifest`.
    #[error("material validation failed for '{card_id}' with {issues} issue(s): {summary}")]
    MaterialValidation {
        /// Sanitized card identifier.
        card_id: String,
        /// Number of validation findings.
        issues: usize,
        /// Condensed diagnostic summary.
        summary: String,
    },
    /// Audio pack failed `validate_audio_graph` (including fail-closed `Commercial` voice gate).
    #[error("audio validation failed with {issues} issue(s): {summary}")]
    AudioValidation {
        /// Number of validation findings.
        issues: usize,
        /// Stem IDs rejected by the commercial voice licensing gate.
        blocked_commercial_stems: Vec<String>,
        /// Condensed diagnostic summary.
        summary: String,
    },
    /// JSON serialization failure while writing manifests or sidecars.
    #[error("failed to serialize {context}: {source}")]
    Serialization {
        /// Artifact or manifest label.
        context: String,
        /// Underlying serializer error.
        #[source]
        source: serde_json::Error,
    },
    /// Filesystem I/O failure while creating directories or writing baked assets.
    #[error("filesystem error at '{path}': {source}")]
    Io {
        /// Relative logical path string associated with the failure.
        path: String,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },
}
