//! Typed error definitions for `ef-commander-chaos-simulator`.

use ef_commander_ai_playtest::PlaytestError;
use ef_mtg_full_rules_audit::RulesAuditError;
use ef_mtg_subgames::SubgameError;
use thiserror::Error;

/// Top-level typed error returned by `ef-commander-chaos-simulator` operations.
#[derive(Debug, Error)]
pub enum ChaosSimError {
    /// Simulation configuration failed validation before executing pods.
    #[error("invalid chaos simulator config: {reason}")]
    InvalidConfig {
        /// Human-readable validation failure detail.
        reason: String,
    },
    /// A simulated pod failed one or more strict runtime invariants.
    #[error("pod {pod_index} violated {violation_count} invariant(s): {first_detail}")]
    InvariantViolation {
        /// Zero-based pod index where the violation occurred.
        pod_index: usize,
        /// Total violations observed in that pod.
        violation_count: usize,
        /// Summary of the first detected violation.
        first_detail: String,
    },
    /// A bridged `ef-mtg-full-rules-audit` check returned an error.
    #[error("rules audit bridge error: {0}")]
    RulesAudit(#[from] RulesAuditError),
    /// A bridged `ef-commander-ai-playtest` check returned an error.
    #[error("playtest bridge error: {0}")]
    Playtest(#[from] PlaytestError),
    /// A bridged `ef-mtg-subgames` operation returned an error.
    #[error("subgame bridge error: {0}")]
    Subgame(#[from] SubgameError),
    /// A bridged `ef-mtg-politics` state verification failed.
    #[error("politics bridge verification failed: {detail}")]
    PoliticsBridge {
        /// Specific mismatch encountered during bridge verification.
        detail: String,
    },
    /// Deterministic JSON serialization or deserialization failed.
    #[error("chaos simulator JSON serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
