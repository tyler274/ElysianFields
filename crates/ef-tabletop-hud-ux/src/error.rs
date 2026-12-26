//! Typed error definitions for `ef-tabletop-hud-ux`.

use thiserror::Error;

/// Errors returned by grouping, auto-tapping, stack/priority HUD, and showcase operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TabletopHudError {
    /// Two or more permanent snapshots carried the same [`ef_mtg_rules::ObjectId`].
    #[error("duplicate permanent object id {object_id} in grouping input")]
    DuplicatePermanentId {
        /// Duplicated permanent identifier.
        object_id: u64,
    },
    /// Grouping invariant check detected missing or extra permanent identifiers.
    #[error("grouping lossless invariant violated: expected {expected} unique ids, got {actual}")]
    LosslessGroupingViolation {
        /// Count of unique input object IDs.
        expected: usize,
        /// Count of unique output object IDs.
        actual: usize,
    },
    /// Available mana sources cannot satisfy the requested mana cost.
    #[error("insufficient mana to pay {required_desc}: {reason}")]
    InsufficientMana {
        /// Human-readable mana cost description.
        required_desc: String,
        /// Reason payment failed.
        reason: String,
    },
    /// Referenced mana source ID does not exist in the planner.
    #[error("unknown mana source object id {object_id}")]
    UnknownManaSource {
        /// Missing source identifier.
        object_id: u64,
    },
    /// Mana source cannot be tapped (already tapped, summoning sick, or preserved).
    #[error("mana source {object_id} is unavailable: {reason}")]
    ManaSourceUnavailable {
        /// Unavailable source identifier.
        object_id: u64,
        /// Explanation of why the source cannot be tapped.
        reason: String,
    },
    /// Requested manual mana color cannot be produced by the specified source.
    #[error("mana source {object_id} cannot produce requested mana `{color_code}`")]
    ManaSourceColorMismatch {
        /// Source identifier.
        object_id: u64,
        /// Requested mana symbol code (`W`/`U`/`B`/`R`/`G`/`C`).
        color_code: char,
    },
    /// Attempted to undo when no prior auto-tap state exists.
    #[error("auto-tap undo stack is empty")]
    UndoStackEmpty,
    /// Priority HUD was constructed without any seated players.
    #[error("priority HUD requires at least one seated player")]
    EmptySeatList,
    /// Specified priority player is not present in the seated player list.
    #[error("priority player {player_id} is not seated")]
    UnknownPriorityPlayer {
        /// Missing player identifier.
        player_id: u64,
    },
    /// Underlying `ef-arena-telemetry-hud` failure.
    #[error("telemetry HUD error: {0}")]
    Telemetry(String),
    /// Underlying `ef-interactive-duel` failure.
    #[error("interactive duel error: {0}")]
    Interactive(String),
    /// JSON serialization error.
    #[error("serialization error: {0}")]
    Serialization(String),
}
