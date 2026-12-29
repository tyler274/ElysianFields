#![forbid(unsafe_code)]
//! Typed errors emitted by `ef-bevy-rules-ecs`.

use ef_layer_dependency_solver::LayerSolverError;
use ef_mtg_rules::{ObjectId, PlayerId, ZoneKind};
use ef_recursive_subgame_engine::WishRejectionReason;
use thiserror::Error;

/// Structured errors across rules staging, CR 613 solving, CR 727 subgames, and replication.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RulesEcsError {
    /// Action failed CR 601.2 / 728 validation and state was rolled back.
    #[error("illegal action for player {player} ({citation}): {reason}")]
    IllegalAction {
        /// Acting player.
        player: PlayerId,
        /// Comprehensive Rules citation.
        citation: &'static str,
        /// Human-readable explanation.
        reason: String,
    },
    /// Referenced player seat does not exist in the ECS world.
    #[error("unknown player seat: {0}")]
    UnknownPlayer(PlayerId),
    /// Referenced object does not exist in the ECS world.
    #[error("unknown object id: {0}")]
    UnknownObject(ObjectId),
    /// Referenced zone was not found.
    #[error("missing zone {zone:?} for owner {owner:?}")]
    MissingZone {
        /// Required zone kind.
        zone: ZoneKind,
        /// Optional owning player.
        owner: Option<PlayerId>,
    },
    /// Error propagated from the CR 613 layer dependency solver.
    #[error("CR 613 layer solver error: {0}")]
    LayerSolver(String),
    /// Subgame depth cap exceeded (`depth > 4`).
    #[error("subgame depth cap exceeded: current depth {current_depth}, max {max_depth}")]
    SubgameDepthExceeded {
        /// Current nesting depth.
        current_depth: usize,
        /// Hard maximum allowed depth.
        max_depth: usize,
    },
    /// Attempted to unwind a subgame when already at root depth `0`.
    #[error("no active subgame to unwind at root depth 0")]
    NoActiveSubgame,
    /// Invalid subgame configuration.
    #[error("invalid subgame configuration: {0}")]
    InvalidSubgameConfig(String),
    /// Sideboard wish rejected across subgame boundary (CR 727.5 / CR 400.11b).
    #[error("wish rejected for player {player} on card {card}: {reason:?}")]
    WishBoundaryViolation {
        /// Requesting player.
        player: PlayerId,
        /// Requested card ID.
        card: ObjectId,
        /// Rejection reason.
        reason: WishRejectionReason,
    },
    /// Fewer than two players were supplied to initialize a match.
    #[error("at least two players required, got {0}")]
    InsufficientPlayers(usize),
    /// Duplicate player ID encountered during setup.
    #[error("duplicate player id: {0}")]
    DuplicatePlayer(PlayerId),
    /// Tier-3 secret entity was illegally marked `Replicated`.
    #[error("tier-3 isolation violation on entity {entity_bits}: {component}")]
    Tier3IsolationViolation {
        /// Raw ECS entity bits for diagnostics.
        entity_bits: u64,
        /// Violating component name.
        component: &'static str,
    },
    /// Tier-2 private entity lacked `SeatVisibilityFilter`.
    #[error("tier-2 visibility filter missing on entity {entity_bits}: {component}")]
    Tier2MissingFilter {
        /// Raw ECS entity bits for diagnostics.
        entity_bits: u64,
        /// Violating component name.
        component: &'static str,
    },
    /// Error propagated from `ef-gpu-ecs-swarms` token bucket registry or trigger queue.
    #[error("token swarm error: {0}")]
    Swarm(String),
    /// Serialization error during snapshot or rollback.
    #[error("serialization error: {0}")]
    Serialization(String),
}

impl From<ef_gpu_ecs_swarms::SwarmError> for RulesEcsError {
    fn from(err: ef_gpu_ecs_swarms::SwarmError) -> Self {
        Self::Swarm(err.to_string())
    }
}

impl From<LayerSolverError> for RulesEcsError {
    fn from(err: LayerSolverError) -> Self {
        Self::LayerSolver(err.to_string())
    }
}

impl From<serde_json::Error> for RulesEcsError {
    fn from(err: serde_json::Error) -> Self {
        Self::Serialization(err.to_string())
    }
}
