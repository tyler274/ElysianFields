//! Planeswalker loyalty abilities, combat damage removal, and SBAs (CR 306.5–306.9, CR 704.5i).

use ef_mtg_rules::{ObjectId, PlayerId};
use serde::{Deserialize, Serialize};

use crate::error::{MechanicError, SorceryTimingContext};

/// Comprehensive Rules citation for zero-loyalty planeswalker SBA.
pub const RULE_PLANESWALKER_ZERO_LOYALTY: &str = "CR 704.5i";

/// A single loyalty ability printed on a planeswalker (CR 606).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoyaltyAbility {
    /// Zero-based index of this loyalty ability on the permanent.
    pub ability_index: usize,
    /// Loyalty counter delta (`+N`, `0`, or `-N`).
    pub delta: i32,
    /// Human-readable description of the ability effect.
    pub effect_label: String,
}

/// Authoritative runtime state for a planeswalker on the battlefield (CR 306).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneswalkerState {
    /// Permanent object identifier.
    pub object_id: ObjectId,
    /// Current controller of the planeswalker.
    pub controller: PlayerId,
    /// Current number of loyalty counters (CR 306.5b).
    pub loyalty: u32,
    /// Whether a loyalty ability of this permanent has already been activated this turn (CR 306.5d).
    pub activated_this_turn: bool,
    /// Available loyalty abilities on this planeswalker.
    pub abilities: Vec<LoyaltyAbility>,
}

/// Outcome returned when a loyalty ability activation succeeds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoyaltyActivationOutcome {
    /// Planeswalker object identifier.
    pub object_id: ObjectId,
    /// Activated ability index.
    pub ability_index: usize,
    /// Applied loyalty delta.
    pub delta: i32,
    /// Loyalty counter count before paying the cost.
    pub previous_loyalty: u32,
    /// Loyalty counter count after paying the cost.
    pub new_loyalty: u32,
    /// Effect label of the activated ability.
    pub effect_label: String,
}

/// State-based action emitted for planeswalkers (CR 704.5i).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaneswalkerSbaAction {
    /// CR 704.5i: put a planeswalker with loyalty 0 into its owner's graveyard.
    PutIntoGraveyard {
        /// Planeswalker object identifier.
        object_id: ObjectId,
        /// Controller at the time the SBA is checked.
        controller: PlayerId,
        /// Rule citation (`CR 704.5i`).
        rule: String,
    },
}

/// Activates a loyalty ability, enforcing sorcery speed, once-per-turn, and cost payment.
///
/// Follows CR 306.5d (timing and once-per-turn restriction) and CR 606.6 (negative loyalty costs
/// cannot be paid if the planeswalker has fewer loyalty counters than the cost).
pub fn activate_loyalty_ability(
    state: &mut PlaneswalkerState,
    controller: PlayerId,
    ability_index: usize,
    timing: SorceryTimingContext,
) -> Result<LoyaltyActivationOutcome, MechanicError> {
    if state.controller != controller {
        return Err(MechanicError::NotController {
            object_id: state.object_id,
            expected: state.controller,
            actual: controller,
        });
    }
    if !timing.is_sorcery_speed_for(controller) {
        return Err(MechanicError::NotSorcerySpeed {
            active_player: timing.active_player,
            phase: timing.phase,
            stack_empty: timing.stack_empty,
        });
    }
    if state.activated_this_turn {
        return Err(MechanicError::LoyaltyAlreadyActivated {
            object_id: state.object_id,
        });
    }

    let ability = state
        .abilities
        .iter()
        .find(|ab| ab.ability_index == ability_index)
        .ok_or(MechanicError::InvalidAbilityIndex {
            object_id: state.object_id,
            index: ability_index,
            count: state.abilities.len(),
        })?;

    let previous_loyalty = state.loyalty;
    let new_loyalty = if ability.delta < 0 {
        let required = ability.delta.unsigned_abs();
        if state.loyalty < required {
            return Err(MechanicError::InsufficientLoyalty {
                object_id: state.object_id,
                required,
                available: state.loyalty,
            });
        }
        state.loyalty - required
    } else {
        let gain = ability.delta.unsigned_abs();
        state
            .loyalty
            .checked_add(gain)
            .ok_or(MechanicError::LoyaltyOverflow {
                object_id: state.object_id,
            })?
    };

    state.loyalty = new_loyalty;
    state.activated_this_turn = true;

    Ok(LoyaltyActivationOutcome {
        object_id: state.object_id,
        ability_index: ability.ability_index,
        delta: ability.delta,
        previous_loyalty,
        new_loyalty,
        effect_label: ability.effect_label.clone(),
    })
}

/// Resets the per-turn loyalty activation flag at the start of a new turn.
pub fn reset_loyalty_activation(state: &mut PlaneswalkerState) {
    state.activated_this_turn = false;
}

/// Removes loyalty counters equal to damage dealt to a planeswalker (CR 306.8).
///
/// Returns the remaining loyalty counter count (saturating at `0`).
pub fn apply_damage_to_planeswalker(state: &mut PlaneswalkerState, damage: u32) -> u32 {
    state.loyalty = state.loyalty.saturating_sub(damage);
    state.loyalty
}

/// Checks planeswalkers for zero loyalty counters and emits `CR 704.5i` actions.
#[must_use]
pub fn check_planeswalker_sba(planeswalkers: &[PlaneswalkerState]) -> Vec<PlaneswalkerSbaAction> {
    planeswalkers
        .iter()
        .filter(|pw| pw.loyalty == 0)
        .map(|pw| PlaneswalkerSbaAction::PutIntoGraveyard {
            object_id: pw.object_id,
            controller: pw.controller,
            rule: RULE_PLANESWALKER_ZERO_LOYALTY.to_owned(),
        })
        .collect()
}
