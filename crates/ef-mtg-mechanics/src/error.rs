//! Shared error and timing types for extended MTG mechanics.

use ef_mtg_rules::{ObjectId, Phase, PlayerId, ZoneKind};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::attachments::AttachmentKind;

/// Timing snapshot used to validate sorcery-speed actions (CR 306.5d, CR 702.6a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SorceryTimingContext {
    /// Active player whose turn it currently is.
    pub active_player: PlayerId,
    /// Current turn phase or step.
    pub phase: Phase,
    /// Whether the stack is currently empty.
    pub stack_empty: bool,
}

impl SorceryTimingContext {
    /// Creates a new timing context.
    #[must_use]
    pub const fn new(active_player: PlayerId, phase: Phase, stack_empty: bool) -> Self {
        Self {
            active_player,
            phase,
            stack_empty,
        }
    }

    /// Returns `true` when `player` may activate a sorcery-speed ability (CR 117.1a).
    #[must_use]
    pub const fn is_sorcery_speed_for(&self, player: PlayerId) -> bool {
        self.active_player.0 == player.0
            && matches!(self.phase, Phase::PrecombatMain | Phase::PostcombatMain)
            && self.stack_empty
    }
}

/// Typed errors emitted by extended mechanics state transitions and validators.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanicError {
    /// Action attempted by a player who does not control the permanent.
    #[error("player {actual} does not control {object_id} (controlled by {expected})")]
    NotController {
        /// Object identifier.
        object_id: ObjectId,
        /// Actual controller.
        expected: PlayerId,
        /// Acting player.
        actual: PlayerId,
    },
    /// Action required sorcery-speed timing (active player, main phase, empty stack).
    #[error(
        "action requires sorcery speed in phase {phase:?} (active={active_player}, stack_empty={stack_empty})"
    )]
    NotSorcerySpeed {
        /// Current active player.
        active_player: PlayerId,
        /// Current turn phase.
        phase: Phase,
        /// Whether the stack was empty.
        stack_empty: bool,
    },
    /// A loyalty ability was already activated on this planeswalker this turn (CR 306.5d).
    #[error("planeswalker {object_id} already activated a loyalty ability this turn")]
    LoyaltyAlreadyActivated {
        /// Planeswalker object identifier.
        object_id: ObjectId,
    },
    /// Supplied loyalty ability index is out of bounds.
    #[error("invalid loyalty ability index {index} for {object_id} (count={count})")]
    InvalidAbilityIndex {
        /// Planeswalker object identifier.
        object_id: ObjectId,
        /// Requested ability index.
        index: usize,
        /// Total available abilities.
        count: usize,
    },
    /// Planeswalker lacks enough loyalty counters to pay a negative loyalty cost (CR 606.6).
    #[error("planeswalker {object_id} lacks loyalty: need {required}, have {available}")]
    InsufficientLoyalty {
        /// Planeswalker object identifier.
        object_id: ObjectId,
        /// Loyalty counters required.
        required: u32,
        /// Loyalty counters currently present.
        available: u32,
    },
    /// Loyalty arithmetic overflowed `u32`.
    #[error("loyalty calculation overflowed for {object_id}")]
    LoyaltyOverflow {
        /// Planeswalker object identifier.
        object_id: ObjectId,
    },
    /// Modal double-faced cards can never transform (CR 712.14a).
    #[error("modal double-faced card {object_id} cannot transform (CR 712.14a)")]
    CannotTransformModalDfc {
        /// DFC object identifier.
        object_id: ObjectId,
    },
    /// Only modal double-faced cards allow choosing a face when casting (CR 712.12).
    #[error("card {object_id} is not a modal double-faced card")]
    NotModalDfc {
        /// DFC object identifier.
        object_id: ObjectId,
    },
    /// Equip validation was invoked on a non-Equipment attachment.
    #[error("attachment {object_id} has kind {actual:?}, expected Equipment")]
    NotEquipment {
        /// Attachment object identifier.
        object_id: ObjectId,
        /// Actual attachment kind.
        actual: AttachmentKind,
    },
    /// Equipment lacks a configured equip cost.
    #[error("equipment {object_id} has no equip cost")]
    MissingEquipCost {
        /// Equipment object identifier.
        object_id: ObjectId,
    },
    /// Equip target is invalid (must be a creature controlled by the activator, CR 702.6a).
    #[error("invalid equip target {target_id} for {attachment_id}: {reason}")]
    InvalidEquipTarget {
        /// Equipment object identifier.
        attachment_id: ObjectId,
        /// Proposed target object identifier.
        target_id: ObjectId,
        /// Explanation of why the target is illegal.
        reason: String,
    },
    /// Mana pool could not pay the required cost.
    #[error("mana payment failed for {context}: {reason}")]
    ManaPaymentFailed {
        /// Operation requiring mana.
        context: String,
        /// Formatted mana error detail.
        reason: String,
    },
    /// Legend rule violation contained no permanents.
    #[error("legend rule violation for {controller} / {name} is empty")]
    EmptyLegendRuleViolation {
        /// Controller of the legendary permanents.
        controller: PlayerId,
        /// Shared legendary name.
        name: String,
    },
    /// Chosen permanent to keep is not part of the legend rule violation.
    #[error("cannot keep {keep_id} for legend rule violation {controller} / {name}")]
    InvalidLegendRuleKeep {
        /// Object identifier proposed to remain on the battlefield.
        keep_id: ObjectId,
        /// Controller of the legendary permanents.
        controller: PlayerId,
        /// Shared legendary name.
        name: String,
    },
    /// Alternate cost was attempted from the wrong game zone.
    #[error("object {object_id} is in zone {actual}, expected {expected}")]
    InvalidZoneForAltCast {
        /// Card object identifier.
        object_id: ObjectId,
        /// Required zone.
        expected: ZoneKind,
        /// Actual zone.
        actual: ZoneKind,
    },
    /// Supplied alternate cost variant does not match the operation.
    #[error("invalid alternate cost kind for {object_id}: {reason}")]
    InvalidAltCostKind {
        /// Card object identifier.
        object_id: ObjectId,
        /// Explanation of the mismatch.
        reason: String,
    },
    /// Escape could not exile the required number of other graveyard cards (CR 702.138).
    #[error("insufficient graveyard cards to exile for escape: need {required}, have {available}")]
    InsufficientGraveyardCards {
        /// Required number of other cards to exile.
        required: usize,
        /// Available other cards in the graveyard.
        available: usize,
    },
    /// A foretold card cannot be cast on the same turn it was foretold (CR 702.143a).
    #[error(
        "foretold card {object_id} cannot be cast on turn {current_turn} (foretold on turn {foretold_turn})"
    )]
    ForetellSameTurnBlocked {
        /// Foretold card object identifier.
        object_id: ObjectId,
        /// Turn on which the card was exiled face-down.
        foretold_turn: u32,
        /// Current turn number.
        current_turn: u32,
    },
    /// Attempted to cast an Adventure's creature half when not currently on an adventure.
    #[error("card {object_id} is not currently exiled on an adventure")]
    NotOnAdventure {
        /// Adventure card object identifier.
        object_id: ObjectId,
    },
    /// Attempted to send an already-adventuring card on a second adventure directly.
    #[error("card {object_id} is already exiled on an adventure")]
    AlreadyOnAdventure {
        /// Adventure card object identifier.
        object_id: ObjectId,
    },
}
