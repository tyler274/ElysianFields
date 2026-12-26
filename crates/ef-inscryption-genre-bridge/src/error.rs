//! Typed errors emitted by the Inscryption-style genre transition bridge.

use thiserror::Error;

use crate::router::GenreNode;

/// Typed errors returned by [`crate::GenreRouter`], snapshots, and showcase runners.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GenreBridgeError {
    /// Requested transition violates the canonical 6-node legality matrix.
    #[error("illegal genre transition from `{from}` to `{to}`")]
    IllegalTransition {
        /// Active source node.
        from: GenreNode,
        /// Rejected target node.
        to: GenreNode,
    },
    /// Attempted to enter or originate from the dormant `ClinicMinigame` entrypoint.
    #[error("dormant entrypoint `{target}` is isolated and unmounted (origin: `{from}`)")]
    DormantEntrypointBlocked {
        /// Origin node attempting entry (or target itself when used as starting node).
        from: GenreNode,
        /// Dormant target node (`ClinicMinigame`).
        target: GenreNode,
    },
    /// A transition was interrupted mid-flight and atomically rolled back.
    #[error(
        "genre transition `{from}` -> `{to}` interrupted at stage `{stage}` (rolled_back={rolled_back})"
    )]
    TransitionInterrupted {
        /// Active source node restored on rollback.
        from: GenreNode,
        /// Target node that failed to activate.
        to: GenreNode,
        /// Stage label where the interruption occurred.
        stage: String,
        /// Whether the pre-transition snapshot was cleanly restored.
        rolled_back: bool,
    },
    /// Snapshot digest verification failed during restore.
    #[error("snapshot digest mismatch: expected {expected:#018x}, actual {actual:#018x}")]
    SnapshotDigestMismatch {
        /// Recomputed FNV-1a 64-bit snapshot digest.
        expected: u64,
        /// Stored snapshot digest.
        actual: u64,
    },
    /// Context field failed domain validation.
    #[error("invalid run context field `{field}`: {reason}")]
    InvalidContextField {
        /// Offending field name.
        field: &'static str,
        /// Human-readable validation detail.
        reason: String,
    },
    /// Underlying `ef-playable-shell` error.
    #[error("playable shell error: {0}")]
    Shell(String),
    /// Underlying `ef-interactive-duel` error.
    #[error("interactive duel error: {0}")]
    InteractiveDuel(String),
    /// Underlying `ef-roguelike-run-engine` error.
    #[error("roguelike engine error: {0}")]
    Roguelike(String),
    /// Underlying `ef-pvpve-betrayal-engine` error.
    #[error("pvpve engine error: {0}")]
    PvPvE(String),
    /// Underlying `ef-stage3d-theater-player` error.
    #[error("stage3d theater error: {0}")]
    Stage3d(String),
    /// Instant skip contract violated (`latency_ms != 0` when skip flag is active).
    #[error("skip transition violated 0ms contract (latency_ms={latency_ms})")]
    SkipLatencyViolation {
        /// Observed non-zero transition latency.
        latency_ms: u64,
    },
    /// JSON serialization or deserialization error.
    #[error("serialization error: {0}")]
    Serialization(String),
}
