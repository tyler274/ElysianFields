//! Declarative `clap 4.6` Asset Studio workflow bridge unifying scene editing,
//! baking, rigging, VFX, audio, and card assets.

#![forbid(unsafe_code)]

pub mod cli;
pub mod error;
pub mod ipc_frame_and_timeout_bounds;
pub mod pipeline;
pub mod report;

pub use cli::{
    AlbumArg, BakeAssetsArgs, CheckCardBundleArgs, ChoreographyArg, CueAudioArgs, InspectSceneArgs,
    PaceArg, PreviewVfxArgs, ProfileArg, RunWorkflowArgs, ScopeArg, StudioCli, StudioCommand,
    ValidateRigArgs,
};
pub use error::StudioBridgeError;
pub use ipc_frame_and_timeout_bounds::{
    DEFAULT_TIMEOUT_MS, IPC_FRAME_HEADER_BYTES, IpcBoundsError, MAX_IPC_FRAME_BYTES,
    MAX_IPC_PAYLOAD_BYTES, MAX_TIMEOUT_MS, MIN_TIMEOUT_MS, STUDIO_IPC_BOUNDS_KANI_HARNESS_COUNT,
    clamp_ipc_frame_len_pure, clamp_timeout_ms_pure, is_request_timed_out_pure,
    validate_ipc_header_and_payload_pure, validate_timeout_ms_pure,
};
pub use pipeline::{
    AudioCueOutput, BakeAssetsOutput, CardBundleCheckOutput, MAX_ART_DIMENSION_PX,
    MAX_ATLAS_DIMENSION_PX, MAX_SAMPLE_RATE_HZ, MAX_SCENE_FILE_BYTES, RigValidationOutput,
    RollbackAction, SceneInspectOutput, StageExecutionRecord, StageStatus, StudioCommandOutput,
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
