//! Headless Bevy `0.20.1` GUI and AccessKit differential snapshot, audit, and script replay harness.

pub mod a11y_audit;
pub mod script_replay;
pub mod snapshot;
pub mod suite;

use thiserror::Error;

/// Typed errors emitted by the headless GUI differential testing harness.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DiffGuiError {
    /// The underlying `ef-game-shell` reported one or more command errors.
    #[error("game shell error: {0}")]
    ShellError(String),
    /// Auto-tapper verification failed or violated a manual lock.
    #[error("auto-tap parity error: {0}")]
    AutoTap(String),
    /// Scene Studio gizmo/undo parity verification failed.
    #[error("scene studio parity error: {0}")]
    SceneParity(String),
    /// MTG rules state construction failed during control-mode evaluation.
    #[error("rules evaluation error: {0}")]
    Rules(String),
    /// Tutorial director operation failed during script replay.
    #[error("tutorial replay error: {0}")]
    Tutorial(String),
    /// A canonical GUI differential scenario failed its invariant checks.
    #[error("scenario `{scenario}` failed: {reason}")]
    ScenarioFailed {
        /// Canonical scenario name.
        scenario: String,
        /// Specific failure description.
        reason: String,
    },
}

pub use a11y_audit::{A11yViolation, audit_gui_snapshot_a11y};
pub use script_replay::{GuiInputAction, GuiInteractionScript, GuiReplayTrace, replay_gui_script};
pub use snapshot::{
    GuiDiffEntry, GuiDiffKind, GuiDiffReport, GuiNodeSnapshot, GuiTreeSnapshot,
    capture_shell_gui_snapshot, compute_tree_hash, diff_gui_snapshots,
};
pub use suite::{GuiDiffSuiteReport, GuiScenarioReport, run_gui_diff_suite};
