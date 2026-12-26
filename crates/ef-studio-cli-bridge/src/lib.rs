//! Declarative `clap 4.6` Asset Studio workflow bridge unifying scene editing,
//! baking, rigging, VFX, audio, and card assets.

#![forbid(unsafe_code)]

pub mod cli;
pub mod error;
pub mod pipeline;
pub mod report;

pub use cli::{
    AlbumArg, BakeAssetsArgs, CheckCardBundleArgs, ChoreographyArg, CueAudioArgs, InspectSceneArgs,
    PaceArg, PreviewVfxArgs, ProfileArg, RunWorkflowArgs, ScopeArg, StudioCli, StudioCommand,
    ValidateRigArgs,
};
pub use error::StudioBridgeError;
pub use pipeline::{
    AudioCueOutput, BakeAssetsOutput, CardBundleCheckOutput, RigValidationOutput, RollbackAction,
    SceneInspectOutput, StageExecutionRecord, StageStatus, StudioCommandOutput,
    StudioWorkflowArtifact, VfxPreviewOutput, WORKFLOW_ARTIFACT_SCHEMA_VERSION,
    WORKFLOW_SIGNATURE_PREFIX, WorkflowStageId, all_album_args, all_pace_args,
    build_default_studio_scene, compute_artifact_digest, dispatch_command, execute_workflow,
    execute_workflow_capturing_rollback, format_signature, select_card_inputs,
    verify_workflow_artifact,
};
pub use report::{
    AudioGateSummaryMetrics, BRIDGED_CRATE_NAMES, RigSummaryMetrics, SceneSummaryMetrics,
    StudioCliBridgeReport, run_studio_cli_bridge_showcase, run_studio_cli_bridge_showcase_json,
};
