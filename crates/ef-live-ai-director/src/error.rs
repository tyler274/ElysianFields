//! Typed error definitions for `ef-live-ai-director`.

use ef_commander_ai_playtest::PlaytestError;
use ef_interactive_duel::InteractiveError;
use ef_mtg_rules::PlayerId;
use thiserror::Error;

/// Convenience result alias for live AI director operations.
pub type Result<T> = std::result::Result<T, AiDirectorError>;

/// Typed errors returned by profile validation, bounded search, explainability,
/// and interactive-session orchestration.
#[derive(Debug, Error)]
pub enum AiDirectorError {
    /// Supplied seat list contained no players.
    #[error("board snapshot must contain at least one seat")]
    EmptySeats,
    /// Evaluator seat was absent from the board snapshot.
    #[error("evaluator seat {evaluator} is missing from the board snapshot")]
    MissingEvaluator {
        /// Missing evaluator seat identifier.
        evaluator: PlayerId,
    },
    /// Same player seat appeared more than once in the board snapshot.
    #[error("duplicate seat {seat} in board snapshot")]
    DuplicateSeat {
        /// Duplicated seat identifier.
        seat: PlayerId,
    },
    /// Search depth, beam width, or node budget was zero.
    #[error("search budget must be non-zero (depth={depth}, width={width}, max_nodes={max_nodes})")]
    ZeroSearchBudget {
        /// Configured search depth.
        depth: u8,
        /// Configured beam width.
        width: usize,
        /// Configured hard node expansion budget.
        max_nodes: usize,
    },
    /// Profile parameters failed finiteness or range checks.
    #[error("invalid AI profile `{tier}`: {reason}")]
    InvalidProfile {
        /// Tier slug or label.
        tier: String,
        /// Human-readable validation failure reason.
        reason: String,
    },
    /// No legal actions were available to search or select.
    #[error("no legal candidate actions available for AI search")]
    NoLegalActions,
    /// Board snapshot violated a rules or arithmetic invariant.
    #[error("invalid board snapshot: {reason}")]
    InvalidBoardState {
        /// Human-readable explanation.
        reason: String,
    },
    /// Error propagated from `ef-interactive-duel`.
    #[error("interactive duel error: {0}")]
    InteractiveSession(#[from] InteractiveError),
    /// Error propagated from `ef-commander-ai-playtest`.
    #[error("commander playtest error: {0}")]
    Playtest(#[from] PlaytestError),
    /// JSON serialization or deserialization failure.
    #[error("AI director serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
