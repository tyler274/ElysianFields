//! Wave R clean-room MTG/Commander mechanics kernel (`g173_triggers_copies_casting_sba`).
//!
//! Covers 4 CR-cited mechanic pillars while reusing existing `ef-mtg-rules` types:
//! 1. **Storm / Cascade / Replicate / Gravestorm / Copy-Spell Stack Ordering & Targets**
//!    (CR 702.40, 702.85, 702.56, 702.69, 707.10) reusing [`TurnSpellCastTracker`],
//!    [`CascadeCard`], [`resolve_cascade`], [`StackSpellToCopy`], and [`copy_spell_on_stack`].
//! 2. **Triggers: Intervening-If, Delayed, Reflexive, LTB/Dies Snapshot & Doublers**
//!    (CR 603.4, 603.7, 603.12, 603.10).
//! 3. **Casting Restrictions, Flash, Alternative vs Additional Costs, X-Cost & Free-Cast**
//!    (CR 601.2f, 118.9, 107.3).
//! 4. **State-Based Actions Edge Cases** (CR 704.5, 702.12, 702.19, 702.2) reusing
//!    [`LETHAL_POISON_COUNTERS`] and [`LossReason`].

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::g159_mutate_copy_mana_combat::{
    CopiedStackSpell, StackSpellToCopy, copy_spell_on_stack,
};
use crate::g162_battles_storm_evasion_turns::{
    CascadeCard, CascadeOutcome, TurnSpellCastTracker, resolve_cascade,
};
use crate::ids::{ObjectId, PlayerId};
use crate::mana::TRINISPHERE_MINIMUM_MANA;
use crate::state::{LETHAL_POISON_COUNTERS, LossReason};

// ============================================================================
// 1. Storm / Cascade / Replicate / Gravestorm / Copy-Spell Stack Ordering
//    (CR 702.40, 702.85, 702.56, 702.69, 707.10)
// ============================================================================

/// Result of creating Replicate copies on the stack (CR 702.56).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplicateOutcome {
    /// Original spell object ID (resolves last in LIFO order).
    pub original_id: ObjectId,
    /// Replicate copies placed on top of the stack (LIFO: last entry resolves first).
    pub copies: Vec<CopiedStackSpell>,
}

/// Computes Gravestorm copy count (CR 702.69: permanents put into graveyards this turn).
#[must_use]
pub const fn compute_gravestorm_copies(permanents_to_graveyard_this_turn: u32) -> u32 {
    permanents_to_graveyard_this_turn
}

/// Resolves Replicate N onto the stack above `original`, optionally retargeting each copy.
#[must_use]
pub fn resolve_replicate_stack(
    original: &StackSpellToCopy,
    times_paid: usize,
    next_id: &mut u64,
    retargets: &[Option<Vec<ObjectId>>],
) -> ReplicateOutcome {
    let mut copies = Vec::with_capacity(times_paid);
    for idx in 0..times_paid {
        let id = ObjectId(*next_id);
        *next_id = next_id.saturating_add(1);
        let new_targets = retargets.get(idx).cloned().flatten();
        copies.push(copy_spell_on_stack(original, id, new_targets));
    }
    ReplicateOutcome {
        original_id: original.original_id,
        copies,
    }
}

/// Returns LIFO resolution order for Storm/Replicate copies above the original spell.
#[must_use]
pub fn lifo_spell_resolution_order(original_id: ObjectId, copy_ids: &[ObjectId]) -> Vec<ObjectId> {
    let mut order: Vec<ObjectId> = copy_ids.iter().copied().rev().collect();
    order.push(original_id);
    order
}

/// Convenience helper invoking [`resolve_cascade`] (CR 702.85).
#[must_use]
pub fn cascade_from_library(
    source_mv: u32,
    library_top_to_bottom: &[CascadeCard],
    seed: u64,
) -> CascadeOutcome {
    resolve_cascade(source_mv, library_top_to_bottom, seed)
}

/// Records a cast on [`TurnSpellCastTracker`] and returns the prior Storm count (CR 702.40).
pub fn record_cast_and_storm_count(tracker: &mut TurnSpellCastTracker, player: PlayerId) -> u32 {
    tracker.record_spell_cast(player)
}

// ============================================================================
// 2. Triggers: Intervening-If, Delayed, Reflexive, LTB Snapshot & Doublers
//    (CR 603.4, 603.7, 603.12, 603.10)
// ============================================================================

/// Verdict for a CR 603.4 intervening-if triggered ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterveningIfVerdict {
    /// Condition was false at trigger time; ability never triggered.
    DidNotTrigger,
    /// Condition became false before resolution; ability did nothing.
    FizzledOnResolution,
    /// Condition held true at both trigger time and resolution.
    Resolved,
}

/// Evaluates CR 603.4 intervening-if gating.
#[must_use]
pub const fn evaluate_intervening_if(
    condition_at_trigger: bool,
    condition_at_resolution: bool,
) -> InterveningIfVerdict {
    if !condition_at_trigger {
        InterveningIfVerdict::DidNotTrigger
    } else if !condition_at_resolution {
        InterveningIfVerdict::FizzledOnResolution
    } else {
        InterveningIfVerdict::Resolved
    }
}

/// Delayed triggered ability scheduled for a future turn (CR 603.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelayedTrigger {
    /// Deterministic delayed trigger ID.
    pub id: u64,
    /// Turn number when this trigger fires.
    pub fires_on_turn: u32,
    /// Whether this delayed trigger has already fired and been consumed.
    pub consumed: bool,
}

/// Fires all unconsumed delayed triggers matching `current_turn`, returning their IDs.
pub fn fire_delayed_triggers(triggers: &mut [DelayedTrigger], current_turn: u32) -> Vec<u64> {
    let mut fired = Vec::new();
    for trig in triggers.iter_mut() {
        if !trig.consumed && trig.fires_on_turn == current_turn {
            trig.consumed = true;
            fired.push(trig.id);
        }
    }
    fired
}

/// Verdict for a CR 603.12 reflexive trigger ("when you do").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReflexiveTriggerVerdict {
    /// Optional cost was declined; reflexive trigger never goes on the stack.
    DeclinedCost,
    /// Optional cost was paid; reflexive trigger is placed on the stack.
    TriggeredOnStack,
}

/// Resolves whether a CR 603.12 reflexive trigger fires.
#[must_use]
pub const fn resolve_reflexive_trigger(optional_cost_paid: bool) -> ReflexiveTriggerVerdict {
    if optional_cost_paid {
        ReflexiveTriggerVerdict::TriggeredOnStack
    } else {
        ReflexiveTriggerVerdict::DeclinedCost
    }
}

/// Computes total trigger instances under additive trigger doublers (e.g., Panharmonicon).
#[must_use]
pub const fn apply_trigger_doublers(base_triggers: u32, doubler_count: u32) -> u32 {
    base_triggers.saturating_mul(1u32.saturating_add(doubler_count))
}

// ============================================================================
// 3. Casting Restrictions, Flash, Alternative vs Additional Costs & X-Cost
//    (CR 601.2f, 118.9, 107.3)
// ============================================================================

/// Printed timing speed of a spell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastTimingKind {
    /// Sorcery-speed spell (main phase, active player, empty stack).
    Sorcery,
    /// Instant-speed spell.
    Instant,
}

/// Errors emitted when a spell violates casting timing or alternative cost rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CastingRuleError {
    /// Sorcery-speed spell lacked main-phase empty-stack timing and lacked Flash.
    #[error("spell cannot be cast at instant speed without flash")]
    RequiresSorcerySpeed,
    /// Player attempted to apply more than one alternative cost (CR 118.9a).
    #[error("cannot apply {count} alternative costs to the same spell (max 1)")]
    MultipleAlternativeCosts {
        /// Number of alternative costs attempted.
        count: u32,
    },
    /// Cannot cast spell when controller is locked by a silence/casting restriction.
    #[error("casting is prohibited by an active restriction")]
    CastingProhibited,
}

/// Validates CR 307.1 / CR 702.8 timing rules for casting a spell.
pub const fn validate_cast_timing(
    timing: CastTimingKind,
    is_active_main_empty_stack: bool,
    has_flash: bool,
    casting_prohibited: bool,
) -> Result<(), CastingRuleError> {
    if casting_prohibited {
        return Err(CastingRuleError::CastingProhibited);
    }
    match timing {
        CastTimingKind::Instant => Ok(()),
        CastTimingKind::Sorcery if is_active_main_empty_stack || has_flash => Ok(()),
        CastTimingKind::Sorcery => Err(CastingRuleError::RequiresSorcerySpeed),
    }
}

/// Enforces CR 118.9a: at most one alternative cost may be applied to a spell.
pub const fn validate_alternative_cost_count(alt_cost_count: u32) -> Result<(), CastingRuleError> {
    if alt_cost_count > 1 {
        Err(CastingRuleError::MultipleAlternativeCosts {
            count: alt_cost_count,
        })
    } else {
        Ok(())
    }
}

/// Resolves chosen `X` under CR 107.3b: free casts force `X = 0`.
#[must_use]
pub const fn resolve_free_cast_x(is_without_paying_mana_cost: bool, chosen_x: u32) -> u32 {
    if is_without_paying_mana_cost {
        0
    } else {
        chosen_x
    }
}

/// Computes total generic cost following CR 601.2f ordering:
/// `(base_generic + additional_generic - reduction_generic)` floored at 0, then
/// raised to `TRINISPHERE_MINIMUM_MANA` (3) when Trinisphere is active.
#[must_use]
pub const fn compute_cr601_2f_total_generic(
    base_generic: u32,
    additional_generic: u32,
    reduction_generic: u32,
    colored_pips: u32,
    trinisphere_active: bool,
) -> u32 {
    let pre_trinisphere_generic = base_generic
        .saturating_add(additional_generic)
        .saturating_sub(reduction_generic);
    if !trinisphere_active {
        return pre_trinisphere_generic;
    }
    let total_mana = pre_trinisphere_generic.saturating_add(colored_pips);
    if total_mana < TRINISPHERE_MINIMUM_MANA {
        TRINISPHERE_MINIMUM_MANA.saturating_sub(colored_pips)
    } else {
        pre_trinisphere_generic
    }
}

// ============================================================================
// 4. State-Based Actions Edge Cases (CR 704.5, 702.12, 702.19, 702.2)
// ============================================================================

/// Outcome of CR 704.5f/g/h creature durability SBA evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreatureSbaVerdict {
    /// Creature survives state-based actions.
    Survives,
    /// Creature is put into graveyard due to 0 or less toughness (ignores Indestructible, CR 704.5f).
    ZeroToughnessGraveyard,
    /// Creature is destroyed by lethal or deathtouch damage (CR 704.5g/h).
    DestroyedByDamage,
}

/// Evaluates creature SBA fate (CR 704.5f/g/h vs Indestructible CR 702.12).
#[must_use]
pub const fn evaluate_creature_sba(
    toughness: i32,
    damage_marked: u32,
    indestructible: bool,
    deathtouch_damage: bool,
) -> CreatureSbaVerdict {
    if toughness <= 0 {
        return CreatureSbaVerdict::ZeroToughnessGraveyard;
    }
    if indestructible {
        return CreatureSbaVerdict::Survives;
    }
    let lethal_by_toughness = damage_marked >= toughness.cast_unsigned();
    if lethal_by_toughness || (deathtouch_damage && damage_marked > 0) {
        CreatureSbaVerdict::DestroyedByDamage
    } else {
        CreatureSbaVerdict::Survives
    }
}

/// Splits combat damage between a single blocker and the defending player (CR 702.19b / 702.2c).
/// Returns `(damage_to_blocker, trample_damage_to_player)`.
#[must_use]
pub const fn assign_trample_deathtouch_damage(
    attacker_power: u32,
    blocker_toughness: u32,
    has_deathtouch: bool,
    has_trample: bool,
) -> (u32, u32) {
    if !has_trample {
        return (attacker_power, 0);
    }
    let lethal_required = if has_deathtouch && blocker_toughness > 0 {
        1
    } else {
        blocker_toughness
    };
    let to_blocker = if attacker_power < lethal_required {
        attacker_power
    } else {
        lethal_required
    };
    (to_blocker, attacker_power.saturating_sub(to_blocker))
}

/// Errors emitted by multi-copy Legend Rule evaluation (CR 704.5j).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LegendRuleError {
    /// Chosen survivor ID is not among the duplicate legends controlled by this player.
    #[error("chosen legend survivor {survivor} is not in controlled legend group")]
    InvalidSurvivor {
        /// Invalid survivor object ID.
        survivor: ObjectId,
    },
}

/// Evaluates CR 704.5j across 2+ identically named legendary permanents.
/// Returns all object IDs sent to their owners' graveyards.
pub fn resolve_legend_rule_multi_copy(
    legend_ids: &[ObjectId],
    chosen_survivor: ObjectId,
) -> Result<Vec<ObjectId>, LegendRuleError> {
    if !legend_ids.contains(&chosen_survivor) {
        return Err(LegendRuleError::InvalidSurvivor {
            survivor: chosen_survivor,
        });
    }
    Ok(legend_ids
        .iter()
        .copied()
        .filter(|&id| id != chosen_survivor)
        .collect())
}

/// Player snapshot input for simultaneous CR 704.5a/b/c loss evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerLossCheckInput {
    /// Player ID.
    pub player: PlayerId,
    /// Current life total.
    pub life: i32,
    /// Current poison counters.
    pub poison_counters: u32,
    /// Whether the player attempted to draw from an empty library since last SBA check.
    pub drew_from_empty_library: bool,
}

/// Evaluates all players simultaneously for CR 704.5a/b/c losses.
#[must_use]
pub fn evaluate_simultaneous_losses(
    inputs: &[PlayerLossCheckInput],
) -> Vec<(PlayerId, LossReason)> {
    let mut losses = Vec::new();
    for entry in inputs {
        if entry.life <= 0 {
            losses.push((entry.player, LossReason::ZeroOrLessLife));
        } else if entry.poison_counters >= LETHAL_POISON_COUNTERS {
            losses.push((entry.player, LossReason::LethalPoison));
        } else if entry.drew_from_empty_library {
            losses.push((entry.player, LossReason::EmptyLibraryDraw));
        }
    }
    losses
}
