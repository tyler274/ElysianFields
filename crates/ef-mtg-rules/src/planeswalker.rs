//! Planeswalker loyalty state, activation guards, damage loss, and CR 704.5i SBAs (CR 306).
//!
//! Reference rules:
//! - CR 306.5b: Planeswalkers enter with loyalty counters equal to their starting loyalty.
//! - CR 306.5d / CR 606.3: Loyalty abilities may only be activated any time the controller could
//!   cast a sorcery and only once per turn per permanent.
//! - CR 606.6: Negative loyalty costs cannot be paid if the planeswalker has fewer counters.
//! - CR 306.8: Damage dealt to a planeswalker removes that many loyalty counters.
//! - CR 704.5i: A planeswalker with loyalty 0 is put into its owner's graveyard.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{ObjectId, PlayerId};
use crate::state::GameState;
use crate::turn::Phase;

/// Comprehensive Rules citation for zero-loyalty planeswalker SBA.
pub const RULE_PLANESWALKER_ZERO_LOYALTY: &str = "CR 704.5i";

/// Specification of a single loyalty ability on a planeswalker (CR 606).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoyaltyAbilitySpec {
    /// Zero-based index of the ability on this planeswalker.
    pub ability_index: usize,
    /// Loyalty counter delta (`+N`, `0`, or `-N`).
    pub delta: i32,
    /// Human-readable description of the ability effect.
    pub label: String,
}

/// Errors returned when a planeswalker loyalty activation fails CR 306.5d / CR 606 guards.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LoyaltyActivationError {
    /// Only the planeswalker's controller may activate its loyalty abilities.
    #[error("player {actual} does not control planeswalker {object_id} (controlled by {expected})")]
    NotController {
        /// Planeswalker object ID.
        object_id: ObjectId,
        /// Actual controller of the planeswalker.
        expected: PlayerId,
        /// Player attempting activation.
        actual: PlayerId,
    },
    /// Loyalty abilities may only be activated at sorcery speed (active player, main phase, empty stack).
    #[error(
        "loyalty ability cannot be activated now (active={active_player}, phase={phase:?}, stack_empty={stack_empty})"
    )]
    NotSorcerySpeed {
        /// Active player for the current turn.
        active_player: PlayerId,
        /// Current step or phase.
        phase: Phase,
        /// Whether the stack is currently empty.
        stack_empty: bool,
    },
    /// At most one loyalty ability of a permanent may be activated per turn (CR 606.3).
    #[error("planeswalker {object_id} already activated a loyalty ability this turn")]
    AlreadyActivatedThisTurn {
        /// Planeswalker object ID.
        object_id: ObjectId,
    },
    /// Negative loyalty cost exceeds current loyalty counters (CR 606.6).
    #[error("planeswalker {object_id} has {available} loyalty counters, cannot pay -{required}")]
    InsufficientLoyalty {
        /// Planeswalker object ID.
        object_id: ObjectId,
        /// Positive cost magnitude required.
        required: u32,
        /// Loyalty counters currently available.
        available: u32,
    },
    /// Positive loyalty delta would overflow `u32`.
    #[error("planeswalker {object_id} loyalty counter overflow")]
    LoyaltyOverflow {
        /// Planeswalker object ID.
        object_id: ObjectId,
    },
}

/// Context required to evaluate CR 306.5d / CR 606 loyalty ability activation guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoyaltyActivationContext {
    /// Planeswalker object ID.
    pub object_id: ObjectId,
    /// Current controller of the planeswalker.
    pub controller: PlayerId,
    /// Player attempting to activate the loyalty ability.
    pub actor: PlayerId,
    /// Active player for the current turn.
    pub active_player: PlayerId,
    /// Current turn step or phase.
    pub phase: Phase,
    /// Whether the stack is currently empty.
    pub stack_empty: bool,
}

/// Authoritative runtime state for a planeswalker permanent (CR 306).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneswalkerState {
    /// Printed starting loyalty (CR 306.5b).
    pub starting_loyalty: u32,
    /// Current number of loyalty counters on the permanent.
    pub loyalty_counters: u32,
    /// Whether a loyalty ability on this permanent has already been activated this turn (CR 606.3).
    pub loyalty_activated_this_turn: bool,
}

impl PlaneswalkerState {
    /// Creates a new planeswalker state initialized with `starting_loyalty` counters.
    #[must_use]
    pub const fn new(starting_loyalty: u32) -> Self {
        Self {
            starting_loyalty,
            loyalty_counters: starting_loyalty,
            loyalty_activated_this_turn: false,
        }
    }

    /// Validates CR 306.5d / CR 606.3 / CR 606.6 guards without mutating state.
    pub fn check_loyalty_activation(
        &self,
        ctx: LoyaltyActivationContext,
        delta: i32,
    ) -> Result<u32, LoyaltyActivationError> {
        if ctx.actor != ctx.controller {
            return Err(LoyaltyActivationError::NotController {
                object_id: ctx.object_id,
                expected: ctx.controller,
                actual: ctx.actor,
            });
        }
        let is_main = matches!(ctx.phase, Phase::PrecombatMain | Phase::PostcombatMain);
        if ctx.actor != ctx.active_player || !is_main || !ctx.stack_empty {
            return Err(LoyaltyActivationError::NotSorcerySpeed {
                active_player: ctx.active_player,
                phase: ctx.phase,
                stack_empty: ctx.stack_empty,
            });
        }
        if self.loyalty_activated_this_turn {
            return Err(LoyaltyActivationError::AlreadyActivatedThisTurn {
                object_id: ctx.object_id,
            });
        }
        if delta < 0 {
            let required = delta.unsigned_abs();
            if self.loyalty_counters < required {
                return Err(LoyaltyActivationError::InsufficientLoyalty {
                    object_id: ctx.object_id,
                    required,
                    available: self.loyalty_counters,
                });
            }
            Ok(self.loyalty_counters - required)
        } else {
            self.loyalty_counters
                .checked_add(delta.unsigned_abs())
                .ok_or(LoyaltyActivationError::LoyaltyOverflow {
                    object_id: ctx.object_id,
                })
        }
    }

    /// Activates a loyalty ability after validating sorcery-speed, once-per-turn, and cost guards.
    pub fn activate_loyalty(
        &mut self,
        ctx: LoyaltyActivationContext,
        delta: i32,
    ) -> Result<LoyaltyChangeOutcome, LoyaltyActivationError> {
        let new_loyalty = self.check_loyalty_activation(ctx, delta)?;
        let previous_loyalty = self.loyalty_counters;
        self.loyalty_counters = new_loyalty;
        self.loyalty_activated_this_turn = true;
        Ok(LoyaltyChangeOutcome {
            object_id: ctx.object_id,
            delta,
            previous_loyalty,
            new_loyalty,
        })
    }

    /// Removes loyalty counters equal to combat or non-combat damage dealt (CR 306.8).
    ///
    /// Saturates at `0` and returns the remaining loyalty counter count.
    pub fn apply_damage(&mut self, damage: u32) -> u32 {
        self.loyalty_counters = self.loyalty_counters.saturating_sub(damage);
        self.loyalty_counters
    }

    /// Resets the once-per-turn loyalty activation flag for a new turn.
    pub const fn reset_turn_activation(&mut self) {
        self.loyalty_activated_this_turn = false;
    }

    /// Returns `true` when loyalty counters have reached `0` (CR 704.5i).
    #[must_use]
    pub const fn is_zero_loyalty(&self) -> bool {
        self.loyalty_counters == 0
    }
}

/// Successful loyalty ability activation summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoyaltyChangeOutcome {
    /// Planeswalker object ID.
    pub object_id: ObjectId,
    /// Loyalty delta applied as cost.
    pub delta: i32,
    /// Loyalty counters before activation.
    pub previous_loyalty: u32,
    /// Loyalty counters after activation.
    pub new_loyalty: u32,
}

/// State-based action emitted when a planeswalker has 0 loyalty counters (CR 704.5i).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneswalkerZeroLoyaltySba {
    /// Planeswalker object ID to put into its owner's graveyard.
    pub object_id: ObjectId,
    /// Controller at the time the SBA is evaluated.
    pub controller: PlayerId,
    /// Comprehensive Rules citation (`"CR 704.5i"`).
    pub rule: &'static str,
}

/// Checks planeswalkers for zero loyalty counters and emits [`PlaneswalkerZeroLoyaltySba`] items.
#[must_use]
pub fn check_planeswalker_zero_loyalty_sbas<'a>(
    planeswalkers: impl IntoIterator<Item = (ObjectId, PlayerId, &'a PlaneswalkerState)>,
) -> Vec<PlaneswalkerZeroLoyaltySba> {
    planeswalkers
        .into_iter()
        .filter(|(_, _, pw)| pw.is_zero_loyalty())
        .map(|(object_id, controller, _)| PlaneswalkerZeroLoyaltySba {
            object_id,
            controller,
            rule: RULE_PLANESWALKER_ZERO_LOYALTY,
        })
        .collect()
}

/// Applies CR 704.5i SBAs to a [`GameState`], moving each zero-loyalty planeswalker from the
/// battlefield into its owner's graveyard. Returns moved object IDs.
pub fn apply_planeswalker_zero_loyalty_sbas(
    state: &mut GameState,
    sbas: &[PlaneswalkerZeroLoyaltySba],
) -> Vec<ObjectId> {
    let mut moved = Vec::new();
    for sba in sbas {
        if state.permanents.contains_key(&sba.object_id) {
            state.move_permanent_to_owner_graveyard(sba.object_id);
            moved.push(sba.object_id);
        }
    }
    moved
}
