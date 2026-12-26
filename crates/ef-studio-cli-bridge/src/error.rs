//! Typed errors emitted by the declarative Asset Studio CLI bridge and workflow executor.

use thiserror::Error;

/// Errors produced when parsing arguments, validating studio artifacts, or executing workflows.
#[derive(Debug, Error)]
pub enum StudioBridgeError {
    /// CLI argument or configuration value failed validation before execution.
    #[error("invalid argument '{field}': {reason}")]
    InvalidArgument {
        /// Argument or field name that failed validation.
        field: String,
        /// Human-readable validation failure reason.
        reason: String,
    },
    /// Scene document structural or script-graph validation failed.
    #[error("scene validation failed for '{scene_id}': {issue_count} issue(s)")]
    SceneValidationFailed {
        /// Identifier of the invalid scene document.
        scene_id: String,
        /// Number of reported structural or script issues.
        issue_count: usize,
    },
    /// Humanoid skeleton or animation rig validation failed.
    #[error("rig validation failed: {reason}")]
    RigValidationFailed {
        /// Description of the rig failure.
        reason: String,
    },
    /// Unified asset pipeline manifest validation failed.
    #[error("asset pipeline validation failed for '{bundle_id}': {issue_count} issue(s)")]
    AssetPipelineFailed {
        /// Logical bundle identifier.
        bundle_id: String,
        /// Number of reported issues across pipeline checks.
        issue_count: usize,
    },
    /// Production asset baker returned an error.
    #[error("asset baker error: {0}")]
    AssetBaker(#[from] ef_asset_baker::AssetBakerError),
    /// Card asset generator returned an error.
    #[error("card asset error: {0}")]
    CardAsset(#[from] ef_card_assets::CardAssetError),
    /// Adaptive audio director returned an error.
    #[error("audio director error: {0}")]
    AudioDirector(#[from] ef_audio_director::AudioDirectorError),
    /// VFX choreography timeline validation or compilation failed.
    #[error("vfx timeline error: {0}")]
    VfxTimeline(#[from] ef_vfx_timeline::TimelineError),
    /// Fail-closed commercial voice gate blocked one or more unbacked cloned assets.
    #[error("commercial voice gate blocked {blocked_count} asset(s): {}", asset_ids.join(", "))]
    CommercialVoiceGateBlocked {
        /// Number of blocked voice assets.
        blocked_count: usize,
        /// Identifiers of the blocked assets.
        asset_ids: Vec<String>,
    },
    /// Workflow stage failed and triggered deterministic rollback of prior stages.
    #[error("workflow stage '{stage}' failed ({reason}); rolled back {rolled_back_count} stage(s)")]
    WorkflowStageFailed {
        /// Stage identifier where failure occurred.
        stage: String,
        /// Cause of failure.
        reason: String,
        /// Number of previously completed stages rolled back.
        rolled_back_count: usize,
        /// Ordered names of rolled-back stages.
        rolled_back_stages: Vec<String>,
    },
    /// Signed workflow artifact failed digest or signature verification.
    #[error("workflow manifest digest mismatch: expected {expected:#018x}, got {actual:#018x}")]
    ManifestDigestMismatch {
        /// Digest recorded inside the manifest.
        expected: u64,
        /// Digest recomputed from canonical manifest content.
        actual: u64,
    },
    /// Signed workflow artifact signature string did not match canonical signature.
    #[error("workflow manifest signature mismatch: expected '{expected}', got '{actual}'")]
    ManifestSignatureMismatch {
        /// Signature recorded inside the manifest.
        expected: String,
        /// Signature recomputed from canonical digest.
        actual: String,
    },
    /// Filesystem I/O failure while reading inputs or writing/rolling back outputs.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// JSON serialization or deserialization failure.
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
