//! Typed errors for combat choreography operations.

use thiserror::Error;

use crate::types::SeatId;

/// Errors returned by [`crate::CombatUxController`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CombatUxError {
    #[error("unknown creature `{0}`")]
    UnknownCreature(String),

    #[error("unknown defender seat `{0}`")]
    UnknownDefender(SeatId),

    #[error("unknown planeswalker `{0}`")]
    UnknownPlaneswalker(String),

    #[error("creature `{0}` cannot attack (defender, tapped, or summoning sick without haste)")]
    CreatureCannotAttack(String),

    #[error("creature `{attacker_id}` cannot attack its own controller seat `{seat}`")]
    CannotAttackSelf { attacker_id: String, seat: SeatId },

    #[error("creature `{attacker_id}` cannot attack its own planeswalker `{planeswalker_id}`")]
    CannotAttackOwnPlaneswalker {
        attacker_id: String,
        planeswalker_id: String,
    },

    #[error("creature `{0}` is not currently declared as an attacker")]
    NotAnAttacker(String),

    #[error("blocker `{blocker_id}` cannot block attacker `{attacker_id}`: {reason}")]
    InvalidBlockerDeclaration {
        blocker_id: String,
        attacker_id: String,
        reason: String,
    },

    #[error("invalid multi-blocker reorder for attacker `{attacker_id}`: {reason}")]
    InvalidBlockerReorder { attacker_id: String, reason: String },
}
