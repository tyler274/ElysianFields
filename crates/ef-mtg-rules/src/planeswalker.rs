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

/// Battle card subtypes (CR 310).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BattleSubtype {
    /// Siege battle protected by an opponent (CR 310.11).
    Siege,
}

/// Typed errors emitted by Battle state transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BattleError {
    /// A Siege battle cannot be protected by its own controller (CR 310.11a).
    #[error("siege protector {protector} cannot equal controller {controller}")]
    ProtectorMatchesController {
        controller: PlayerId,
        protector: PlayerId,
    },
}

/// Outcome returned when damage is dealt to a Battle (CR 310.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleDamageOutcome {
    pub object_id: ObjectId,
    pub previous_defense: u32,
    pub remaining_defense: u32,
    pub triggered_flip_cast: bool,
}

/// Tracks a Battle permanent's defense counters, protector, and flip trigger state (CR 310).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleState {
    pub object_id: ObjectId,
    pub subtype: BattleSubtype,
    pub controller: PlayerId,
    pub protector: PlayerId,
    pub defense_counters: u32,
    pub back_face_ready_to_cast: bool,
}

impl BattleState {
    /// Creates a new Siege battle, rejecting `protector == controller` (CR 310.11a).
    pub fn new_siege(
        object_id: ObjectId,
        controller: PlayerId,
        protector: PlayerId,
        starting_defense: u32,
    ) -> Result<Self, BattleError> {
        if protector == controller {
            return Err(BattleError::ProtectorMatchesController {
                controller,
                protector,
            });
        }
        Ok(Self {
            object_id,
            subtype: BattleSubtype::Siege,
            controller,
            protector,
            defense_counters: starting_defense,
            back_face_ready_to_cast: starting_defense == 0,
        })
    }

    /// Returns `true` when defense counters have dropped to `0`.
    #[must_use]
    pub const fn defeated(&self) -> bool {
        self.defense_counters == 0
    }

    /// Removes `damage` defense counters, flagging `back_face_ready_to_cast` on transition to `0`.
    pub fn apply_damage(&mut self, damage: u32) -> BattleDamageOutcome {
        let previous = self.defense_counters;
        self.defense_counters = self.defense_counters.saturating_sub(damage);
        let triggered_flip_cast = previous > 0 && self.defense_counters == 0;
        if triggered_flip_cast {
            self.back_face_ready_to_cast = true;
        }
        BattleDamageOutcome {
            object_id: self.object_id,
            previous_defense: previous,
            remaining_defense: self.defense_counters,
            triggered_flip_cast,
        }
    }

    /// Updates the Siege protector, enforcing `new_protector != controller`.
    pub fn change_protector(&mut self, new_protector: PlayerId) -> Result<(), BattleError> {
        if new_protector == self.controller {
            return Err(BattleError::ProtectorMatchesController {
                controller: self.controller,
                protector: new_protector,
            });
        }
        self.protector = new_protector;
        Ok(())
    }
}

/// Hard ceiling on emblems tracked per registry preventing unbounded allocation.
pub const MAX_EMBLEMS_PER_REGISTRY: usize = 256;

/// Command-zone Emblem descriptor representing a permanent non-removable effect (CR 114).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmblemDescriptor {
    pub emblem_id: ObjectId,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub source_card: String,
    pub effect_summary: String,
    /// Always `true` under CR 114.2 (emblems reside exclusively in the command zone).
    pub in_command_zone: bool,
}

impl EmblemDescriptor {
    /// Creates a new command-zone emblem owned and controlled by `owner`.
    #[must_use]
    pub fn new_command_zone(
        emblem_id: ObjectId,
        owner: PlayerId,
        source_card: impl Into<String>,
        effect_summary: impl Into<String>,
    ) -> Self {
        Self {
            emblem_id,
            owner,
            controller: owner,
            source_card: source_card.into(),
            effect_summary: effect_summary.into(),
            in_command_zone: true,
        }
    }
}

/// Bounded registry of active command-zone Emblems (CR 114).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmblemRegistry {
    emblems: Vec<EmblemDescriptor>,
}

impl EmblemRegistry {
    /// Creates an empty emblem registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of active emblems.
    #[must_use]
    pub fn len(&self) -> usize {
        self.emblems.len()
    }

    /// Returns `true` when no emblems exist.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.emblems.is_empty()
    }

    /// Adds an emblem to the command zone, returning `false` if at `MAX_EMBLEMS_PER_REGISTRY`.
    pub fn push(&mut self, mut emblem: EmblemDescriptor) -> bool {
        if self.emblems.len() >= MAX_EMBLEMS_PER_REGISTRY {
            return false;
        }
        emblem.in_command_zone = true;
        self.emblems.push(emblem);
        true
    }

    /// Lists all active emblems controlled by `player`.
    #[must_use]
    pub fn for_controller(&self, player: PlayerId) -> Vec<&EmblemDescriptor> {
        self.emblems
            .iter()
            .filter(|e| e.controller == player)
            .collect()
    }
}
