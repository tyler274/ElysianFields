//! Wave V clean-room MTG/Commander mechanics kernel
//! (`g177_ring_counterspell_mutate_freeze`).
//!
//! Covers 4 CR-cited mechanic pillars while reusing existing `ef-mtg-rules` types:
//! 1. **The Ring Tempts You (CR 701.52)**: all 4 emblem tiers, Ring-bearer selection and
//!    re-selection, legendary grant, skulk blocking, attack loot trigger, combat-damage
//!    3-life loss, reusing [`RingTemptsState`].
//! 2. **Counterspell Legality & Stack Counter State (CR 701.5)**: valid/invalid targets,
//!    uncounterable spells/grants, Ward-vs-uncounterable interaction, counter-exile
//!    replacement, reusing [`WardOutcome`] and [`resolve_ward`].
//! 3. **Mutate Leave-Battlefield Interactions (CR 727.3c)**: Persist, Undying,
//!    Luminous Broodmoth, Mimic Vat/Imprint, Symbiote redirect, and conditional returns.
//! 4. **Freeze, Stun Stacking, Triggered Animation & Modal Validation (CR 611.2b, 700.2)**:
//!    freeze effects, CR 122.1d stun counter ordering, cycling-triggered animation, and
//!    single/multi/choose-two modal validation reusing [`ModalSpellSpec`],
//!    [`ModalCastError`], [`ModalCastOutcome`], and [`validate_modal_cast`].

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

use crate::g158_morph_mutate_classes_split::{WardOutcome, resolve_ward};
use crate::g168_mutate_daynight_dungeons_costs::RingTemptsState;
use crate::g172_vehicles_time_layers_split::{
    ModalCastError, ModalCastOutcome, ModalSpellSpec, validate_modal_cast,
};
use crate::ids::ObjectId;
use crate::zones::ZoneKind;

// ============================================================================
// 1. The Ring Tempts You (CR 701.52)
// ============================================================================

/// Read-only snapshot of all four Ring emblem tiers (CR 701.52c).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RingTierSnapshot {
    /// Unlocked tier (`0..=4`).
    pub unlocked_tier: u32,
    /// Current Ring-bearer creature, if any.
    pub ring_bearer: Option<ObjectId>,
    /// Tier 1: bearer is legendary.
    pub bearer_is_legendary: bool,
    /// Tier 2: bearer attacks -> draw then discard trigger unlocked.
    pub attack_loot_unlocked: bool,
    /// Tier 3: bearer blocked by creature -> controller sacrifices blocker at EOT.
    pub block_sacrifice_unlocked: bool,
    /// Tier 4: bearer deals combat damage to player -> each opponent loses 3 life.
    pub combat_damage_life_loss: u32,
}

/// Wrapper around [`RingTemptsState`] exposing all four CR 701.52c emblem tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WaveVRingTracker {
    /// Underlying Ring state.
    pub inner: RingTemptsState,
}

impl WaveVRingTracker {
    /// Creates an untempted Ring tracker.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            inner: RingTemptsState::new(),
        }
    }

    /// Tempts the player, advancing tier (capped at 4) and optionally selecting a bearer.
    pub fn tempt(&mut self, chosen_bearer: Option<ObjectId>) -> RingTierSnapshot {
        let _ = self.inner.tempt(chosen_bearer);
        self.snapshot()
    }

    /// Clears the Ring-bearer designation when `object_id` leaves or changes controller.
    pub fn clear_bearer_if_matches(&mut self, object_id: ObjectId) -> bool {
        self.inner.clear_bearer_if_matches(object_id)
    }

    /// Checks whether a candidate blocker can legally block the Ring-bearer (Tier 1 skulk).
    #[must_use]
    pub fn can_block_bearer(&self, blocker_power: i32, bearer_power: i32) -> bool {
        self.inner.can_block_bearer(blocker_power, bearer_power)
    }

    /// Returns `true` when attacking with `attacker` triggers Tier 2 loot (draw, discard).
    #[must_use]
    pub fn on_bearer_attacks(&self, attacker: ObjectId) -> bool {
        self.inner.ring_bearer == Some(attacker) && self.inner.unlocked_tier() >= 2
    }

    /// Returns `true` when becoming blocked by a creature triggers Tier 3 blocker sacrifice.
    #[must_use]
    pub fn on_bearer_becomes_blocked(&self, attacker: ObjectId) -> bool {
        self.inner.ring_bearer == Some(attacker) && self.inner.unlocked_tier() >= 3
    }

    /// Returns life each opponent loses when `attacker` deals combat damage to a player (Tier 4).
    #[must_use]
    pub fn on_bearer_combat_damage_player(&self, attacker: ObjectId) -> u32 {
        if self.inner.ring_bearer == Some(attacker) {
            self.inner.combat_damage_opponent_life_loss()
        } else {
            0
        }
    }

    /// Produces a full tier snapshot.
    #[must_use]
    pub fn snapshot(&self) -> RingTierSnapshot {
        let tier = self.inner.unlocked_tier();
        let has_bearer = self.inner.ring_bearer.is_some();
        RingTierSnapshot {
            unlocked_tier: tier,
            ring_bearer: self.inner.ring_bearer,
            bearer_is_legendary: self.inner.bearer_is_legendary(),
            attack_loot_unlocked: has_bearer && tier >= 2,
            block_sacrifice_unlocked: has_bearer && tier >= 3,
            combat_damage_life_loss: self.inner.combat_damage_opponent_life_loss(),
        }
    }
}

// ============================================================================
// 2. Counterspell Legality & Stack Counter State (CR 701.5)
// ============================================================================

/// Kind of object targeted by a counterspell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CounterspellTargetKind {
    /// Legal spell on the stack.
    SpellOnStack,
    /// Legal activated or triggered ability on the stack.
    AbilityOnStack,
    /// Invalid permanent on the battlefield (not counterable).
    PermanentOnBattlefield,
    /// Missing or removed stack object.
    Missing,
}

/// Resolution outcome for a CR 701.5 counter effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CounterspellOutcome {
    /// Target countered and put into owner's graveyard.
    CounteredToGraveyard,
    /// Target countered and exiled via replacement effect (e.g. Dissipate / Rest in Peace).
    CounteredToExile,
    /// Counterspell fizzled because target was not a legal stack object.
    FizzledIllegalTarget,
    /// Target cannot be countered; stays on the stack.
    BypassedUncounterable,
}

/// Validates whether a counterspell target is legally on the stack (CR 701.5a).
#[must_use]
pub const fn is_counterspell_target_valid(kind: CounterspellTargetKind) -> bool {
    matches!(
        kind,
        CounterspellTargetKind::SpellOnStack | CounterspellTargetKind::AbilityOnStack
    )
}

/// Evaluates resolving a counterspell against target legality, uncounterability, and exile replacement.
#[must_use]
pub const fn evaluate_counterspell_cr701_5(
    target_kind: CounterspellTargetKind,
    target_uncounterable: bool,
    exile_replacement_active: bool,
) -> CounterspellOutcome {
    if !is_counterspell_target_valid(target_kind) {
        return CounterspellOutcome::FizzledIllegalTarget;
    }
    if target_uncounterable {
        return CounterspellOutcome::BypassedUncounterable;
    }
    if exile_replacement_active {
        CounterspellOutcome::CounteredToExile
    } else {
        CounterspellOutcome::CounteredToGraveyard
    }
}

/// Re-exports [`resolve_ward`] for counterspell-vs-Ward interactions (CR 702.21a).
#[must_use]
pub const fn check_counterspell_ward_interaction(
    ward_paid: bool,
    spell_uncounterable: bool,
) -> WardOutcome {
    resolve_ward(ward_paid, spell_uncounterable)
}

// ============================================================================
// 3. Mutate Leave-Battlefield Interactions (CR 727.3c)
// ============================================================================

/// Single card component in a merged mutated permanent stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutateComponentRecord {
    /// Component object ID.
    pub object_id: ObjectId,
    /// True when the component is a token (does not return from graveyard/exile).
    pub is_token: bool,
}

/// Leave-the-battlefield interaction tested on a merged mutated permanent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MutateLtbEffectKind {
    /// Normal dies/moves to graveyard (all components go separately).
    NormalGraveyard,
    /// Persist (CR 702.79): returns non-tokens with `-1/-1` counter if no `-1/-1` counter.
    Persist,
    /// Undying (CR 702.93): returns non-tokens with `+1/+1` counter if no `+1/+1` counter.
    Undying,
    /// Luminous Broodmoth: returns non-tokens with flying counter if permanent lacked flying.
    LuminousBroodmoth,
    /// Mimic Vat / Imprint: exiles components and records imprinted IDs.
    MimicVatImprint,
    /// Symbiote / bounce-to-hand redirect returning each component separately.
    SymbioteToHand,
    /// Conditional return effect that fires only when `condition_met` is `true`.
    ConditionalReturn,
}

/// Input flags describing counters/status on the mutated permanent before leaving.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutateLtbContext {
    /// Count of `+1/+1` counters on the permanent before leaving.
    pub plus_one_counters: u32,
    /// Count of `-1/-1` counters on the permanent before leaving.
    pub minus_one_counters: u32,
    /// True if permanent had flying.
    pub had_flying: bool,
    /// True when a conditional return predicate is satisfied.
    pub condition_met: bool,
}

/// Outcome of moving a merged mutated permanent off the battlefield (CR 727.3c).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutateLtbReturnOutcome {
    /// Destination zone for returned/moved non-token components.
    pub destination: ZoneKind,
    /// Non-token component object IDs moved separately.
    pub components_moved: Vec<ObjectId>,
    /// `+1/+1` counters placed on each returned component.
    pub added_plus_one_counters: u32,
    /// `-1/-1` counters placed on each returned component.
    pub added_minus_one_counters: u32,
    /// True when each returned component gains a flying counter.
    pub granted_flying: bool,
    /// Imprinted card IDs captured (Mimic Vat / Imprint).
    pub imprinted_cards: Vec<ObjectId>,
    /// Number of separate component objects processed.
    pub separate_component_count: usize,
}

/// Resolves CR 727.3c leave-battlefield interactions for merged mutated permanents.
#[must_use]
pub fn resolve_mutate_ltb_cr727_3c(
    components: &[MutateComponentRecord],
    kind: MutateLtbEffectKind,
    ctx: MutateLtbContext,
) -> MutateLtbReturnOutcome {
    let nontokens: Vec<ObjectId> = components
        .iter()
        .filter(|c| !c.is_token)
        .map(|c| c.object_id)
        .collect();
    let count = nontokens.len();

    match kind {
        MutateLtbEffectKind::NormalGraveyard => MutateLtbReturnOutcome {
            destination: ZoneKind::Graveyard,
            components_moved: nontokens,
            added_plus_one_counters: 0,
            added_minus_one_counters: 0,
            granted_flying: false,
            imprinted_cards: Vec::new(),
            separate_component_count: count,
        },
        MutateLtbEffectKind::Persist => {
            if ctx.minus_one_counters == 0 {
                MutateLtbReturnOutcome {
                    destination: ZoneKind::Battlefield,
                    components_moved: nontokens,
                    added_plus_one_counters: 0,
                    added_minus_one_counters: 1,
                    granted_flying: false,
                    imprinted_cards: Vec::new(),
                    separate_component_count: count,
                }
            } else {
                MutateLtbReturnOutcome {
                    destination: ZoneKind::Graveyard,
                    components_moved: nontokens,
                    added_plus_one_counters: 0,
                    added_minus_one_counters: 0,
                    granted_flying: false,
                    imprinted_cards: Vec::new(),
                    separate_component_count: count,
                }
            }
        }
        MutateLtbEffectKind::Undying => {
            if ctx.plus_one_counters == 0 {
                MutateLtbReturnOutcome {
                    destination: ZoneKind::Battlefield,
                    components_moved: nontokens,
                    added_plus_one_counters: 1,
                    added_minus_one_counters: 0,
                    granted_flying: false,
                    imprinted_cards: Vec::new(),
                    separate_component_count: count,
                }
            } else {
                MutateLtbReturnOutcome {
                    destination: ZoneKind::Graveyard,
                    components_moved: nontokens,
                    added_plus_one_counters: 0,
                    added_minus_one_counters: 0,
                    granted_flying: false,
                    imprinted_cards: Vec::new(),
                    separate_component_count: count,
                }
            }
        }
        MutateLtbEffectKind::LuminousBroodmoth => {
            if !ctx.had_flying {
                MutateLtbReturnOutcome {
                    destination: ZoneKind::Battlefield,
                    components_moved: nontokens,
                    added_plus_one_counters: 0,
                    added_minus_one_counters: 0,
                    granted_flying: true,
                    imprinted_cards: Vec::new(),
                    separate_component_count: count,
                }
            } else {
                MutateLtbReturnOutcome {
                    destination: ZoneKind::Graveyard,
                    components_moved: nontokens,
                    added_plus_one_counters: 0,
                    added_minus_one_counters: 0,
                    granted_flying: false,
                    imprinted_cards: Vec::new(),
                    separate_component_count: count,
                }
            }
        }
        MutateLtbEffectKind::MimicVatImprint => MutateLtbReturnOutcome {
            destination: ZoneKind::Exile,
            components_moved: nontokens.clone(),
            added_plus_one_counters: 0,
            added_minus_one_counters: 0,
            granted_flying: false,
            imprinted_cards: nontokens,
            separate_component_count: count,
        },
        MutateLtbEffectKind::SymbioteToHand => MutateLtbReturnOutcome {
            destination: ZoneKind::Hand,
            components_moved: nontokens,
            added_plus_one_counters: 0,
            added_minus_one_counters: 0,
            granted_flying: false,
            imprinted_cards: Vec::new(),
            separate_component_count: count,
        },
        MutateLtbEffectKind::ConditionalReturn => {
            let dest = if ctx.condition_met {
                ZoneKind::Battlefield
            } else {
                ZoneKind::Graveyard
            };
            MutateLtbReturnOutcome {
                destination: dest,
                components_moved: nontokens,
                added_plus_one_counters: 0,
                added_minus_one_counters: 0,
                granted_flying: false,
                imprinted_cards: Vec::new(),
                separate_component_count: count,
            }
        }
    }
}

// ============================================================================
// 4. Freeze, Stun Stacking, Triggered Animation & Modal Validation (CR 611.2b, 700.2)
// ============================================================================

/// Tracks freeze effects ("doesn't untap during next untap step") and CR 122.1d stun counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FreezeAndStunState {
    /// Remaining skipped untap steps from freeze effects (CR 611.2b).
    pub freeze_turns: u32,
    /// Stun counters currently on the permanent (CR 122.1d).
    pub stun_counters: u32,
    /// True when the permanent is currently tapped.
    pub tapped: bool,
}

impl FreezeAndStunState {
    /// Creates a new freeze/stun tracker.
    #[must_use]
    pub const fn new(tapped: bool) -> Self {
        Self {
            freeze_turns: 0,
            stun_counters: 0,
            tapped,
        }
    }

    /// Adds `turns` freeze skipped-untap steps.
    pub fn add_freeze(&mut self, turns: u32) {
        self.freeze_turns = self.freeze_turns.saturating_add(turns);
    }

    /// Adds `count` stun counters (CR 122.1d).
    pub fn add_stun(&mut self, count: u32) {
        self.stun_counters = self.stun_counters.saturating_add(count);
    }

    /// Processes an untap step, returning `true` if the permanent actually untaps.
    ///
    /// When both a freeze effect and a stun counter exist on a tapped permanent,
    /// the freeze prevents the untap event from occurring, so CR 122.1d stun replacement
    /// does not trigger and the stun counter remains intact for a later untap step.
    pub fn process_untap_step(&mut self) -> bool {
        if !self.tapped {
            if self.freeze_turns > 0 {
                self.freeze_turns -= 1;
            }
            return false;
        }
        if self.freeze_turns > 0 {
            self.freeze_turns -= 1;
            return false;
        }
        if self.stun_counters > 0 {
            self.stun_counters -= 1;
            return false;
        }
        self.tapped = false;
        true
    }
}

/// Cycling-triggered temporary animation state (e.g. Reptilian Reflection pattern).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TriggeredAnimationState {
    /// True while animated as a creature until end of turn.
    pub is_creature: bool,
    /// Power while animated.
    pub power: i32,
    /// Toughness while animated.
    pub toughness: i32,
    /// Grants trample while animated.
    pub has_trample_and_haste: bool,
}

impl TriggeredAnimationState {
    /// Creates an inanimate enchantment state.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            is_creature: false,
            power: 0,
            toughness: 0,
            has_trample_and_haste: false,
        }
    }

    /// Animates into a `power`/`toughness` creature with Trample and Haste until EOT.
    pub const fn trigger_animate(&mut self, power: i32, toughness: i32) {
        self.is_creature = true;
        self.power = power;
        self.toughness = toughness;
        self.has_trample_and_haste = true;
    }

    /// Cleans up temporary animation at end of turn.
    pub const fn cleanup_end_of_turn(&mut self) {
        self.is_creature = false;
        self.power = 0;
        self.toughness = 0;
        self.has_trample_and_haste = false;
    }
}

/// Validates a single-mode spell cast (CR 700.2) via [`validate_modal_cast`].
pub fn validate_single_mode_cast(
    total_modes: usize,
    chosen: usize,
    mode_has_legal_target: &[bool],
) -> Result<ModalCastOutcome, ModalCastError> {
    validate_modal_cast(
        ModalSpellSpec {
            total_modes,
            min_choices: 1,
            max_choices: 1,
            allow_repeats: false,
            escalate_extra_per_mode: 0,
        },
        &[chosen],
        mode_has_legal_target,
    )
}

/// Validates a multi-mode spell cast with optional repeats (CR 700.2) via [`validate_modal_cast`].
pub fn validate_multi_mode_cast(
    total_modes: usize,
    chosen_modes: &[usize],
    allow_repeats: bool,
    mode_has_legal_target: &[bool],
) -> Result<ModalCastOutcome, ModalCastError> {
    validate_modal_cast(
        ModalSpellSpec {
            total_modes,
            min_choices: 1,
            max_choices: total_modes.max(chosen_modes.len()),
            allow_repeats,
            escalate_extra_per_mode: 0,
        },
        chosen_modes,
        mode_has_legal_target,
    )
}

/// Validates a choose-two modal spell cast (CR 700.2) via [`validate_modal_cast`].
pub fn validate_choose_two_mode_cast(
    total_modes: usize,
    chosen_modes: &[usize],
    allow_repeats: bool,
    mode_has_legal_target: &[bool],
) -> Result<ModalCastOutcome, ModalCastError> {
    validate_modal_cast(
        ModalSpellSpec {
            total_modes,
            min_choices: 2,
            max_choices: 2,
            allow_repeats,
            escalate_extra_per_mode: 0,
        },
        chosen_modes,
        mode_has_legal_target,
    )
}
