//! Typed errors returned by the CR 727 recursive subgame engine.

use thiserror::Error;

use crate::types::{ObjectId, PlayerId, WishRejectionReason, ZoneKind};

/// Errors produced when validating, entering, mutating, or unwinding recursive subgames.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SubgameEngineError {
    /// Entering another subgame would exceed the hard depth cap (`MAX_SUBGAME_DEPTH`).
    #[error("subgame depth cap exceeded: current depth {current_depth}, max depth {max_depth}")]
    DepthCapExceeded {
        /// Active nesting depth prior to the rejected push.
        current_depth: usize,
        /// Hard ceiling enforced for this stack (`<= MAX_SUBGAME_DEPTH`).
        max_depth: usize,
    },
    /// Caller requested a `max_depth` ceiling above the engine hard cap.
    #[error("requested max_depth {requested} exceeds engine hard limit {hard_limit}")]
    InvalidMaxDepthConfig {
        /// Caller-supplied ceiling.
        requested: usize,
        /// Engine-enforced hard limit (`MAX_SUBGAME_DEPTH`).
        hard_limit: usize,
    },
    /// Caller supplied too few participants to start a game or subgame.
    #[error("game or subgame requires at least {min_players} players, got {actual}")]
    InsufficientPlayers {
        /// Minimum required seat count.
        min_players: usize,
        /// Actual seat count supplied.
        actual: usize,
    },
    /// Caller supplied duplicate player IDs when initializing a pod or subgame.
    #[error("duplicate player ID {player} in participant list")]
    DuplicatePlayer {
        /// Repeated player identifier.
        player: PlayerId,
    },
    /// Referenced player is not seated in the active scope.
    #[error("player {player} is not present in depth {depth}")]
    UnknownPlayer {
        /// Missing player identifier.
        player: PlayerId,
        /// Scope depth queried.
        depth: usize,
    },
    /// Referenced player is already eliminated in the active scope.
    #[error("player {player} is already eliminated at depth {depth}")]
    PlayerEliminated {
        /// Eliminated player identifier.
        player: PlayerId,
        /// Scope depth queried.
        depth: usize,
    },
    /// Attempted to unwind when at root depth `0` (no active subgame).
    #[error("no active subgame frame to unwind (at root depth 0)")]
    NoActiveSubgame,
    /// Attempted to mutate or query a subgame-only operation while no frames exist.
    #[error("no suspended parent frame exists at root depth 0")]
    NoParentFrame,
    /// Referenced card object was not found in the expected zone.
    #[error("card {card} not found in {zone:?} for player {player} at depth {depth}")]
    CardNotFoundInZone {
        /// Missing card object ID.
        card: ObjectId,
        /// Player whose zone was searched.
        player: PlayerId,
        /// Zone inspected.
        zone: ZoneKind,
        /// Scope depth queried.
        depth: usize,
    },
    /// Outside-the-game ("wish") request violated the subgame sideboard boundary.
    #[error("wish boundary violation for player {player} card {card} at depth {depth}: {reason:?}")]
    SideboardBoundaryViolation {
        /// Requesting player.
        player: PlayerId,
        /// Requested card object ID.
        card: ObjectId,
        /// Scope depth where the wish was attempted.
        depth: usize,
        /// Specific boundary rule violated.
        reason: WishRejectionReason,
    },
    /// Stack frame pop requested on an empty stack at the active depth.
    #[error("stack is empty at depth {depth}")]
    EmptyStack {
        /// Scope depth queried.
        depth: usize,
    },
    /// Restored parent game state failed bit-exact pre-penalty digest verification.
    #[error(
        "parent digest mismatch on unwind from depth {resolved_depth}: expected 0x{expected:016x}, got 0x{actual:016x}"
    )]
    ParentDigestMismatch {
        /// Depth of the frame that failed parity check.
        resolved_depth: usize,
        /// Pre-suspension parent digest.
        expected: u64,
        /// Restored pre-penalty parent digest.
        actual: u64,
    },
    /// Snapshot JSON serialization or deserialization failed.
    #[error("snapshot codec error: {detail}")]
    SnapshotCodec {
        /// Human-readable serde error detail.
        detail: String,
    },
    /// Starting life or fixed penalty configuration was invalid.
    #[error("invalid game configuration: {detail}")]
    InvalidConfig {
        /// Reason configuration was rejected.
        detail: String,
    },
}

impl From<serde_json::Error> for SubgameEngineError {
    fn from(err: serde_json::Error) -> Self {
        Self::SnapshotCodec {
            detail: err.to_string(),
        }
    }
}
