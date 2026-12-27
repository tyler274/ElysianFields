//! Headless Bevy `0.20.1` declarative Scene Studio document model, bounded Undo/Redo
//! command stack, typed `SceneScriptGraph` DAG validator/evaluator, and [`SceneStudioPlugin`].

#![forbid(unsafe_code)]

pub mod gizmo;
pub mod history;
pub mod hot_reload;
pub mod inspector;
pub mod plugin;
pub mod scene_doc;
pub mod scripting;
pub mod studio_timeline_and_preset_bounds;

use thiserror::Error;

pub use studio_timeline_and_preset_bounds::{
    DEFAULT_CAMERA_FOV_DDEG, DEFAULT_PRESETS, DEFAULT_TIMELINE_MS, MAX_CAMERA_FOV_DDEG,
    MAX_PRESETS, MAX_TIMELINE_MS, MIN_CAMERA_FOV_DDEG, MIN_PRESETS, MIN_TIMELINE_MS,
    STUDIO_SCENE_SCHEMA_VERSION, StudioBoundError, clamp_camera_fov_ddeg_pure,
    clamp_preset_slot_pure, clamp_timeline_ms_pure, validate_camera_fov_ddeg_pure,
    validate_preset_slot_pure, validate_timeline_ms_pure,
};

/// Errors produced by Scene Studio document edits, history operations, and script evaluation.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SceneStudioError {
    /// Referenced node ID does not exist in the scene document.
    #[error("scene node '{node_id}' not found")]
    NodeNotFound {
        /// Missing node identifier.
        node_id: String,
    },
    /// Attempted to insert a node whose ID already exists.
    #[error("duplicate scene node id '{node_id}'")]
    DuplicateNodeId {
        /// Colliding node identifier.
        node_id: String,
    },
    /// Node transform failed finiteness, scale, or unit quaternion checks.
    #[error("invalid transform on node '{node_id}': {reason}")]
    InvalidTransform {
        /// Node identifier with the bad transform.
        node_id: String,
        /// Specific validation failure.
        reason: String,
    },
    /// Reparenting or insertion would introduce a parent hierarchy cycle.
    #[error("parent cycle detected linking '{node_id}' to '{parent_id}'")]
    ParentCycle {
        /// Node being reparented.
        node_id: String,
        /// Candidate parent causing the cycle.
        parent_id: String,
    },
    /// Command violated a structural or semantic precondition.
    #[error("invalid scene edit: {reason}")]
    InvalidEdit {
        /// Precondition failure message.
        reason: String,
    },
    /// Requested undo when the undo stack is empty.
    #[error("nothing to undo")]
    NothingToUndo,
    /// Requested redo when the redo stack is empty.
    #[error("nothing to redo")]
    NothingToRedo,
    /// Script graph failed structural, type, arity, or cycle validation.
    #[error("invalid script graph '{graph_id}': {issue_count} issue(s)")]
    InvalidScriptGraph {
        /// Script graph identifier.
        graph_id: String,
        /// Number of reported validation issues.
        issue_count: usize,
        /// Sorted node IDs involved in cycles, if any.
        cycle_nodes: Vec<String>,
    },
    /// Script evaluation exceeded its deterministic step budget.
    #[error("script evaluation exceeded step budget of {max_steps}")]
    StepBudgetExceeded {
        /// Configured maximum step limit.
        max_steps: usize,
    },
}

pub use gizmo::{
    GizmoAxis, GizmoDragInput, GizmoDragResult, GizmoMode, MIN_GIZMO_SCALE, SnapMode, SnapSettings,
    compute_gizmo_edit,
};
pub use history::{
    DEFAULT_MAX_HISTORY_DEPTH, EditOutcome, HistoryEntry, SceneEditCommand, SceneHistoryStack,
    apply_edit, redo, undo,
};
pub use hot_reload::{
    AssetFileSnapshot, HotReloadEvent, HotReloadEventKind, HotReloadTracker,
    reconcile_asset_snapshots,
};
pub use inspector::{
    EntityInspectorSnapshot, HierarchyRow, PropertySummary, SelectedNodeDetail,
    inspect_scene_hierarchy,
};
pub use plugin::{
    ActiveSceneDoc, ActiveSceneHistory, PendingScriptEvent, SceneScriptRuntime, SceneStudioPlugin,
    build_headless_scene_studio_app,
};
pub use scene_doc::{
    EfSceneDoc, NodeKind, PropertyValue, QUAT_NORM_EPSILON, SCENE_DOC_SCHEMA_VERSION, SceneNode,
    SceneValidationIssue, SceneValidationReport, Transform3D, VisibilityMode, compute_scene_digest,
    validate_scene_doc,
};
pub use scripting::{
    CompareOp, DEFAULT_MAX_SCRIPT_STEPS, EmittedAction, PortType, SceneScriptGraph, ScriptEdge,
    ScriptEvalState, ScriptEvent, ScriptNode, ScriptNodeKind, ScriptPort, ScriptValidationIssue,
    ScriptValidationReport, default_ports_for, evaluate_script_event, validate_script_graph,
};
