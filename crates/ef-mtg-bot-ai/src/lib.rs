//! Deterministic multiplayer threat-assessment bot AI and 10 Commander/tournament archetypes.

pub mod archetypes;
pub mod policy;
pub mod threat;

use ef_mtg_rules::PlayerId;
use thiserror::Error;

pub use archetypes::{
    ArchetypeProfile, DeckArchetype, DeckBlueprint, all_archetypes, archetype_profile,
    build_archetype_deck_blueprint,
};
pub use policy::{BotActionChoice, BotTurnDecision, LegalActionFlags, choose_multiplayer_action};
pub use threat::{
    SeatBoardSummary, ThreatAssessmentReport, ThreatScore, evaluate_multiplayer_threats,
};

/// Typed errors returned by bot AI validation or serialization helpers.
#[derive(Debug, Error)]
pub enum BotAiError {
    /// Provided seat table did not include any players.
    #[error("seat board summary list must not be empty")]
    EmptySeatList,
    /// Evaluator seat identifier was missing from the supplied board summary.
    #[error("evaluator seat {evaluator} is missing from the board summary")]
    MissingEvaluator {
        /// Missing evaluator seat identifier.
        evaluator: PlayerId,
    },
    /// Selected target seat is invalid for the current evaluation context.
    #[error("target seat {target} is not a valid opponent")]
    InvalidTarget {
        /// Invalid target seat identifier.
        target: PlayerId,
    },
    /// JSON serialization or deserialization failure.
    #[error("bot AI serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
