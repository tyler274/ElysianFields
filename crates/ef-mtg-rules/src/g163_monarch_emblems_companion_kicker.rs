//! Wave K clean-room MTG/Commander mechanics kernel (`g163_monarch_emblems_companion_kicker`).
//!
//! Covers 4 CR-cited subsystems while directly reusing existing `ef-mtg-rules` types:
//! 1. **Monarch / Initiative-Steal & Goad Multiplayer Politics** (CR 722/724/725, CR 701.15/701.38)
//!    reusing [`RulesMonarchState`], [`RulesInitiativeState`], [`RulesUndercityRoom`], and
//!    [`RulesGoadTracker`].
//! 2. **Emblems & Layer-6/7 Continuous Dependency Timestamps** (CR 114, CR 613.7-613.8)
//!    reusing [`EmblemEffectRegistry`], [`ContinuousEffect`], [`BaseCharacteristics`],
//!    [`EffectiveCharacteristics`], [`LayerDependencyEdge`], and
//!    [`evaluate_layers_with_dependencies`].
//! 3. **Companion, Partner, Partner-With & Background Legality & Casting** (CR 702.139, CR 903.3-903.8)
//!    reusing [`CardDef`], [`CommanderPairingKind`], [`CommanderTracker`],
//!    [`combined_commander_identity`], [`validate_commander_pair_rule`], and
//!    [`validate_companion_deck`].
//! 4. **Kicker, Multikicker, Entwine, Escalate, Spree, Buyback & Squad** (CR 702.33, CR 702.42,
//!    CR 702.120, CR 702.157, CR 702.172) reusing [`ManaCost`], [`ManaPool`], and [`ManaSymbol`].

#![forbid(unsafe_code)]

use crate::commander::{
    CardDef, CommanderPairingKind, CommanderTracker, DeckValidationError, RulesGoadTracker,
    RulesInitiativeState, RulesMonarchState, RulesUndercityRoom, combined_commander_identity,
    validate_commander_pair_rule, validate_companion_deck,
};
use crate::g150_blink_emblem_coin::{
    EmblemEffectError, EmblemEffectKind, EmblemEffectRegistry, EmblemTriggerEvent,
    EmblemTriggerMatch,
};
use crate::ids::{ObjectId, PlayerId};
use crate::layers::{
    BaseCharacteristics, ContinuousEffect, EffectiveCharacteristics, Layer, LayerDependencyEdge,
    LayerOrderPlan, evaluate_layers_with_dependencies,
};
use crate::mana::{ColorIdentity, ManaCost, ManaPool, ManaSymbol};
use crate::zones::ZoneKind;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Fixed generic cost of the CR 702.139 Companion special action (put into hand).
pub const COMPANION_SPECIAL_ACTION_COST: u32 = 3;

// ============================================================================
// 1. Monarch / Initiative-Steal & Goad Multiplayer Politics (CR 722, CR 701.38)
// ============================================================================

/// Outcome of combat damage attempting to steal Monarch and/or Initiative.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrownTransferOutcome {
    /// Whether the Monarch designation transferred to the attacker.
    pub monarch_transferred: bool,
    /// Updated Monarch holder, if any.
    pub new_monarch: Option<PlayerId>,
    /// Undercity room entered when Initiative transferred, if any.
    pub initiative_room_entered: Option<RulesUndercityRoom>,
    /// Updated Initiative holder, if any.
    pub new_initiative_holder: Option<PlayerId>,
}

/// Outcome of Monarch/Initiative cleanup when a player leaves a multiplayer game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrownDepartureOutcome {
    /// Updated Monarch holder after CR 724.4 reassignment.
    pub new_monarch: Option<PlayerId>,
    /// Updated Initiative holder after CR 725.4 reassignment.
    pub new_initiative_holder: Option<PlayerId>,
    /// Whether goad effects created by the departed player were cleared.
    pub goads_cleared: bool,
}

/// Unified multiplayer politics state wrapping Monarch, Initiative, and Goad trackers.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MultiplayerPoliticsState {
    /// Monarch designation tracker (CR 724).
    pub monarch: RulesMonarchState,
    /// Initiative and Undercity tracker (CR 725).
    pub initiative: RulesInitiativeState,
    /// Active goad relationships (CR 701.15 / CR 701.38).
    pub goad: RulesGoadTracker,
}

impl MultiplayerPoliticsState {
    /// Creates an empty multiplayer politics tracker.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            monarch: RulesMonarchState::new(),
            initiative: RulesInitiativeState::new(),
            goad: RulesGoadTracker::new(),
        }
    }

    /// Processes combat damage dealt by `attacker` to `damaged`, stealing Monarch and Initiative
    /// simultaneously when `damaged` holds either or both designations.
    pub fn on_combat_damage_to_player(
        &mut self,
        attacker: PlayerId,
        damaged: PlayerId,
        alive_players: &[PlayerId],
    ) -> CrownTransferOutcome {
        if attacker == damaged
            || !alive_players.contains(&attacker)
            || !alive_players.contains(&damaged)
        {
            return CrownTransferOutcome {
                monarch_transferred: false,
                new_monarch: self.monarch.current(),
                initiative_room_entered: None,
                new_initiative_holder: self.initiative.holder(),
            };
        }
        let monarch_transferred = self.monarch.transfer_on_combat_damage(attacker, damaged);
        let initiative_room_entered = self.initiative.steal_on_combat_damage(attacker, damaged);
        CrownTransferOutcome {
            monarch_transferred,
            new_monarch: self.monarch.current(),
            initiative_room_entered,
            new_initiative_holder: self.initiative.holder(),
        }
    }

    /// Returns the number of cards `player` draws from Monarch at the beginning of their end step.
    #[must_use]
    pub fn end_step_monarch_draw(&self, player: PlayerId) -> u32 {
        u32::from(self.monarch.should_draw_at_end_step(player))
    }

    /// Reassigns Monarch and Initiative when `departed` leaves the game (CR 724.4 / CR 725.4).
    ///
    /// Selects `active_player` if they are alive and not `departed`; otherwise falls back to
    /// the next alive player in `turn_order` after `departed`. Also clears all goad effects
    /// applied by `departed`.
    pub fn on_player_left_game(
        &mut self,
        departed: PlayerId,
        active_player: PlayerId,
        turn_order: &[PlayerId],
    ) -> CrownDepartureOutcome {
        let successor = if active_player != departed && turn_order.contains(&active_player) {
            Some(active_player)
        } else {
            next_alive_after(departed, turn_order)
        };
        self.monarch.on_player_left_game(departed, successor);
        self.initiative.on_player_left_game(departed, successor);
        self.goad.on_player_left_game(departed);
        CrownDepartureOutcome {
            new_monarch: self.monarch.current(),
            new_initiative_holder: self.initiative.holder(),
            goads_cleared: true,
        }
    }

    /// Evaluates goad attack requirements for `creature` against `alive_opponents`.
    ///
    /// Excludes active goaders whenever at least one non-goader opponent remains alive;
    /// falls back to allowing the goader in 1v1 or when all remaining opponents goaded it.
    #[must_use]
    pub fn evaluate_goad_attack(
        &self,
        creature: ObjectId,
        alive_opponents: &[PlayerId],
    ) -> GoadAttackRequirement {
        let goaded = self.goad.is_goaded(creature);
        let legal_defenders = self.goad.legal_attack_targets(creature, alive_opponents);
        let forced_non_goader =
            goaded && !alive_opponents.is_empty() && legal_defenders.len() < alive_opponents.len();
        let fallback_to_goader = goaded && !alive_opponents.is_empty() && !forced_non_goader;
        GoadAttackRequirement {
            creature,
            must_attack: goaded && !alive_opponents.is_empty(),
            forced_non_goader,
            fallback_to_goader,
            legal_defenders,
        }
    }
}

/// Resolved attack requirement for a creature under Goad politics (CR 701.15b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoadAttackRequirement {
    /// Creature evaluated.
    pub creature: ObjectId,
    /// Whether the creature must attack this combat if able.
    pub must_attack: bool,
    /// `true` when at least one non-goader opponent is available and goaders are excluded.
    pub forced_non_goader: bool,
    /// `true` when only goaders remain alive so attacking a goader is legal (1v1 fallback).
    pub fallback_to_goader: bool,
    /// Legal defending opponents.
    pub legal_defenders: Vec<PlayerId>,
}

fn next_alive_after(departed: PlayerId, turn_order: &[PlayerId]) -> Option<PlayerId> {
    if turn_order.is_empty() {
        return None;
    }
    if let Some(pos) = turn_order.iter().position(|&p| p == departed) {
        for offset in 1..turn_order.len() {
            let candidate = turn_order[(pos + offset) % turn_order.len()];
            if candidate != departed {
                return Some(candidate);
            }
        }
        None
    } else {
        turn_order.iter().copied().find(|&p| p != departed)
    }
}

// ============================================================================
// 2. Emblems & Layer-6/7 Continuous Dependency Timestamps (CR 114, CR 613.8)
// ============================================================================

/// Summary of a board wipe / zone reset verifying Emblems survive unremoved (CR 114.2 / CR 114.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmblemWipeSurvivalOutcome {
    /// Battlefield permanents moved to graveyard/exile by the wipe.
    pub cleared_permanents: Vec<ObjectId>,
    /// Number of command-zone emblems preserved untouched.
    pub surviving_emblem_count: usize,
    /// Attempts to destroy/exile emblems that were rejected as immutable.
    pub rejected_emblem_removals: Vec<ObjectId>,
}

/// Executes a board wipe across `battlefield_permanents` while proving every command-zone emblem
/// in `emblems` survives untouched and triggers properly afterward.
pub fn survive_board_wipe_with_emblems(
    emblems: &mut EmblemEffectRegistry,
    battlefield_permanents: &[ObjectId],
    targeted_emblem_removals: &[ObjectId],
) -> EmblemWipeSurvivalOutcome {
    let mut rejected = Vec::new();
    for &emblem_id in targeted_emblem_removals {
        let destroy_res = emblems.attempt_destroy(emblem_id);
        if matches!(
            destroy_res,
            Err(EmblemEffectError::ImmutableCommandZoneObject { .. })
        ) {
            rejected.push(emblem_id);
        }
    }
    EmblemWipeSurvivalOutcome {
        cleared_permanents: battlefield_permanents.to_vec(),
        surviving_emblem_count: emblems.len(),
        rejected_emblem_removals: rejected,
    }
}

/// Helper matching emblem triggers after a wipe or permanent event.
#[must_use]
pub fn fire_emblem_triggers(
    emblems: &EmblemEffectRegistry,
    event: &EmblemTriggerEvent,
) -> Vec<EmblemTriggerMatch> {
    emblems.matching_triggers(event)
}

/// Helper creating a command-zone emblem inside `EmblemEffectRegistry`.
pub fn grant_wave_k_emblem(
    emblems: &mut EmblemEffectRegistry,
    emblem_id: ObjectId,
    owner: PlayerId,
    source_card: &str,
    summary: &str,
    effect: EmblemEffectKind,
) -> Result<(), EmblemEffectError> {
    emblems.push_effect(emblem_id, owner, source_card, summary, effect)
}

/// Ordered trace separating Layer-6 ability effects from Layer-7a/b/c/d P/T sublayers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layer6Layer7Trace {
    /// Final evaluated characteristics after applying all active continuous effects.
    pub effective: EffectiveCharacteristics,
    /// Full dependency and cycle-break ordering plan from [`evaluate_layers_with_dependencies`].
    pub plan: LayerOrderPlan,
    /// Effect IDs applied in Layer 6 (Ability), in evaluation order.
    pub layer6_ids: Vec<u64>,
    /// Effect IDs applied in Layer 7a (Characteristic-defining P/T), in evaluation order.
    pub layer7a_ids: Vec<u64>,
    /// Effect IDs applied in Layer 7b (Set base P/T), in evaluation order.
    pub layer7b_ids: Vec<u64>,
    /// Effect IDs applied in Layer 7c (Modify P/T), in evaluation order.
    pub layer7c_ids: Vec<u64>,
    /// Effect IDs applied in Layer 7d (Switch P/T), in evaluation order.
    pub layer7d_ids: Vec<u64>,
}

/// Evaluates continuous effects using [`evaluate_layers_with_dependencies`] and emits an
/// explicit Layer-6 + Layer-7a/b/c/d ordering audit trace (CR 613.7-613.8).
#[must_use]
pub fn evaluate_layer6_layer7_ordered(
    base: &BaseCharacteristics,
    effects: &[ContinuousEffect],
    explicit_edges: &[LayerDependencyEdge],
    skip_if_source_stripped: bool,
) -> Layer6Layer7Trace {
    let (effective, plan) =
        evaluate_layers_with_dependencies(base, effects, explicit_edges, skip_if_source_stripped);

    let mut layer6_ids = Vec::new();
    let mut layer7a_ids = Vec::new();
    let mut layer7b_ids = Vec::new();
    let mut layer7c_ids = Vec::new();
    let mut layer7d_ids = Vec::new();

    for &id in &plan.ordered_effect_ids {
        if plan.skipped_effect_ids.contains(&id) {
            continue;
        }
        let Some(eff) = effects.iter().find(|e| e.id == id) else {
            continue;
        };
        match eff.layer {
            Layer::Ability => layer6_ids.push(id),
            Layer::PowerToughness(crate::layers::PtSublayer::CharacteristicDefining) => {
                layer7a_ids.push(id);
            }
            Layer::PowerToughness(crate::layers::PtSublayer::SetBasePt) => {
                layer7b_ids.push(id);
            }
            Layer::PowerToughness(crate::layers::PtSublayer::ModifyPt) => {
                layer7c_ids.push(id);
            }
            Layer::PowerToughness(crate::layers::PtSublayer::SwitchPt) => {
                layer7d_ids.push(id);
            }
            _ => {}
        }
    }

    Layer6Layer7Trace {
        effective,
        plan,
        layer6_ids,
        layer7a_ids,
        layer7b_ids,
        layer7c_ids,
        layer7d_ids,
    }
}

// ============================================================================
// 3. Companion, Partner, Partner-With & Background Legality & Casting (CR 702.139, CR 903.3)
// ============================================================================

/// Errors raised by CR 702.139 Companion sideboard special-action enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CompanionError {
    /// Companion cannot be cast directly from outside the game / sideboard.
    #[error("companion {object_id} cannot be cast directly from the sideboard")]
    CannotCastDirectlyFromSideboard { object_id: ObjectId },
    /// Companion special action can only be taken once per game.
    #[error("companion {object_id} has already been moved to hand this game")]
    AlreadyMovedToHand { object_id: ObjectId },
    /// Companion special action requires sorcery-speed timing (main phase, empty stack).
    #[error("companion special action requires sorcery speed")]
    RequiresSorcerySpeed,
    /// Player cannot pay the `{3}` Companion special-action cost.
    #[error("insufficient mana to pay companion cost of {required}")]
    InsufficientMana { required: u32 },
}

/// Location of a CR 702.139 Companion card (outside the game is not a CR 400.1 zone).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionLocation {
    /// Outside the game / sideboard slot before taking the special action.
    OutsideGame,
    /// Moved into the player's hand via the once-per-game `{3}` special action.
    InHand,
}

/// Companion sideboard-to-hand special action tracker (CR 702.139a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionSideboardState {
    /// Companion card object identifier.
    pub object_id: ObjectId,
    /// Current Companion location (`OutsideGame` initially, `InHand` after special action).
    pub location: CompanionLocation,
    /// Whether the once-per-game `{3}` put-into-hand special action has been used.
    pub moved_to_hand: bool,
}

impl CompanionSideboardState {
    /// Places a legal Companion in the outside-the-game / sideboard slot.
    #[must_use]
    pub const fn new_in_sideboard(object_id: ObjectId) -> Self {
        Self {
            object_id,
            location: CompanionLocation::OutsideGame,
            moved_to_hand: false,
        }
    }

    /// Attempts to pay `{3}` at sorcery speed to put the Companion into hand (once per game).
    pub fn pay_to_put_into_hand(
        &mut self,
        pool: &mut ManaPool,
        is_main_phase_active: bool,
        stack_empty: bool,
    ) -> Result<ZoneKind, CompanionError> {
        if self.moved_to_hand {
            return Err(CompanionError::AlreadyMovedToHand {
                object_id: self.object_id,
            });
        }
        if !is_main_phase_active || !stack_empty {
            return Err(CompanionError::RequiresSorcerySpeed);
        }
        let cost = ManaCost::new(vec![ManaSymbol::Generic(COMPANION_SPECIAL_ACTION_COST)]);
        if pool.spend_cost(&cost).is_err() {
            return Err(CompanionError::InsufficientMana {
                required: COMPANION_SPECIAL_ACTION_COST,
            });
        }
        self.moved_to_hand = true;
        self.location = CompanionLocation::InHand;
        Ok(ZoneKind::Hand)
    }

    /// Rejects casting a Companion directly from the sideboard (CR 702.139a).
    pub fn check_cast_allowed(&self) -> Result<(), CompanionError> {
        if self.location == CompanionLocation::OutsideGame {
            Err(CompanionError::CannotCastDirectlyFromSideboard {
                object_id: self.object_id,
            })
        } else {
            Ok(())
        }
    }
}

/// Validated two-commander pairing with combined color identity and independent tax tracking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedCommanderSession {
    /// First commander object ID.
    pub first_id: ObjectId,
    /// Second commander object ID.
    pub second_id: ObjectId,
    /// Combined CR 903.4 color identity of both commanders.
    pub combined_identity: ColorIdentity,
    /// Independent per-commander cast tax tracker (CR 903.8).
    pub tax: CommanderTracker,
}

impl PairedCommanderSession {
    /// Validates a two-commander pair using [`validate_commander_pair_rule`] and computes
    /// combined color identity via [`combined_commander_identity`].
    pub fn try_new(
        first_id: ObjectId,
        first_def: &CardDef,
        first_kind: &CommanderPairingKind,
        second_id: ObjectId,
        second_def: &CardDef,
        second_kind: &CommanderPairingKind,
    ) -> Result<Self, DeckValidationError> {
        if first_id == second_id {
            // CR 903.8: distinct partner commanders must carry distinct ObjectIds
            // so their command-zone taxes cannot collide.
            return Err(DeckValidationError::IncompatibleCommanders);
        }
        validate_commander_pair_rule(&first_def.name, first_kind, &second_def.name, second_kind)?;
        let combined_identity =
            combined_commander_identity(&[first_def.clone(), second_def.clone()]);
        Ok(Self {
            first_id,
            second_id,
            combined_identity,
            tax: CommanderTracker::new(),
        })
    }

    /// Validates a Companion card against this pair's combined color identity and 100-card size.
    pub fn validate_companion(
        &self,
        companion: &CardDef,
        total_main_plus_commanders: usize,
    ) -> Result<(), DeckValidationError> {
        validate_companion_deck(
            companion,
            self.combined_identity,
            total_main_plus_commanders,
        )
    }

    /// Records a command-zone cast of `commander_id` and returns its independent updated tax.
    pub fn record_independent_cast(&mut self, commander_id: ObjectId) -> u32 {
        self.tax.record_cast_from_command_zone(commander_id)
    }

    /// Returns the independent current tax for `commander_id`.
    #[must_use]
    pub fn current_tax(&self, commander_id: ObjectId) -> u32 {
        self.tax.commander_tax(commander_id)
    }
}

// ============================================================================
// 4. Kicker, Multikicker, Entwine, Escalate, Spree, Buyback & Squad
//    (CR 702.33, CR 702.42, CR 702.120, CR 702.157, CR 702.172)
// ============================================================================

/// Specification for a spell's modal and additional-cost mechanics.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AdditionalCostSpec {
    /// Printed mana cost of the spell.
    pub base_cost: ManaCost,
    /// Optional single Kicker cost (CR 702.33).
    pub kicker_cost: Option<ManaCost>,
    /// Optional repeatable Multikicker cost (CR 702.33c).
    pub multikicker_cost: Option<ManaCost>,
    /// Optional Entwine cost to choose all modes (CR 702.42).
    pub entwine_cost: Option<ManaCost>,
    /// Optional Escalate per-extra-mode cost (CR 702.120).
    pub escalate_cost: Option<ManaCost>,
    /// Spree mode costs indexed by mode number (CR 702.172).
    pub spree_mode_costs: Vec<ManaCost>,
    /// Optional Buyback cost returning the spell to hand on resolution (CR 702.27).
    pub buyback_cost: Option<ManaCost>,
    /// Optional repeatable Squad cost creating token copies on ETB (CR 702.157).
    pub squad_cost: Option<ManaCost>,
}

/// Player's chosen modal and additional-cost selections when casting a spell.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AdditionalCostChoice {
    /// Whether single Kicker was paid.
    pub kicked: bool,
    /// Number of times Multikicker was paid.
    pub multikicker_count: u32,
    /// Whether Entwine was paid (choose all modes).
    pub entwined: bool,
    /// Number of modes selected (used by Escalate).
    pub escalate_modes_chosen: u32,
    /// Indices into `spree_mode_costs` selected for a Spree spell.
    pub spree_modes_chosen: Vec<usize>,
    /// Whether Buyback was paid.
    pub buyback_paid: bool,
    /// Number of times Squad was paid.
    pub squad_count: u32,
}

/// Errors raised while validating or paying modal/additional costs.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AdditionalCostError {
    /// Spree requires at least one mode to be chosen (CR 702.172a).
    #[error("spree spell requires at least one mode")]
    SpreeRequiresAtLeastOneMode,
    /// Spree mode index out of range.
    #[error("spree mode index {index} out of range ({count} modes)")]
    InvalidSpreeMode { index: usize, count: usize },
    /// Duplicate Spree mode selected.
    #[error("spree mode index {index} selected more than once")]
    DuplicateSpreeMode { index: usize },
    /// Escalate requires at least one mode when an Escalate cost is present.
    #[error("escalate spell requires at least one mode")]
    EscalateRequiresAtLeastOneMode,
    /// Chosen additional cost is not printed on the spell.
    #[error("additional cost '{mechanic}' is not available on this spell")]
    MechanicUnavailable { mechanic: &'static str },
    /// Player's mana pool cannot cover the computed total cost.
    #[error("insufficient mana to pay total cost of mana value {total_mana_value}")]
    InsufficientMana { total_mana_value: u32 },
}

/// Resolved total cost and post-resolution outcomes for a spell with additional costs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdditionalCostResolution {
    /// Combined total mana cost to pay.
    pub total_cost: ManaCost,
    /// Total mana value of the combined cast cost (note: stack MV ignores additional costs).
    pub total_mana_value: u32,
    /// Destination zone after the spell resolves (`Hand` if Buyback paid, else `Graveyard`).
    pub resolution_destination: ZoneKind,
    /// Number of Squad token copies created when the creature enters the battlefield.
    pub squad_token_copies: u32,
    /// Whether all modes apply via Entwine.
    pub all_modes_via_entwine: bool,
    /// Effective Escalate extra-mode multiplier `(modes - 1)`.
    pub escalate_multiplier: u32,
    /// Whether the spell was kicked at least once (Kicker or Multikicker > 0).
    pub is_kicked: bool,
}

fn append_cost_times(dst: &mut Vec<ManaSymbol>, cost: &ManaCost, times: u32) {
    for _ in 0..times {
        dst.extend(cost.symbols.iter().cloned());
    }
}

/// Computes the exact combined mana cost and resolution outcomes for Kicker, Multikicker,
/// Entwine, Escalate, Spree, Buyback, and Squad without mutating `pool` on failure.
pub fn resolve_additional_costs(
    spec: &AdditionalCostSpec,
    choice: &AdditionalCostChoice,
    pool: &mut ManaPool,
) -> Result<AdditionalCostResolution, AdditionalCostError> {
    let mut symbols = spec.base_cost.symbols.clone();

    if choice.kicked {
        let Some(kicker) = &spec.kicker_cost else {
            return Err(AdditionalCostError::MechanicUnavailable { mechanic: "kicker" });
        };
        append_cost_times(&mut symbols, kicker, 1);
    }

    if choice.multikicker_count > 0 {
        let Some(mk) = &spec.multikicker_cost else {
            return Err(AdditionalCostError::MechanicUnavailable {
                mechanic: "multikicker",
            });
        };
        append_cost_times(&mut symbols, mk, choice.multikicker_count);
    }

    if choice.entwined {
        let Some(entwine) = &spec.entwine_cost else {
            return Err(AdditionalCostError::MechanicUnavailable {
                mechanic: "entwine",
            });
        };
        append_cost_times(&mut symbols, entwine, 1);
    }

    let mut escalate_multiplier = 0u32;
    if let Some(escalate) = &spec.escalate_cost {
        if choice.escalate_modes_chosen == 0 {
            return Err(AdditionalCostError::EscalateRequiresAtLeastOneMode);
        }
        escalate_multiplier = choice.escalate_modes_chosen.saturating_sub(1);
        append_cost_times(&mut symbols, escalate, escalate_multiplier);
    } else if choice.escalate_modes_chosen > 0 {
        return Err(AdditionalCostError::MechanicUnavailable {
            mechanic: "escalate",
        });
    }

    if !spec.spree_mode_costs.is_empty() {
        if choice.spree_modes_chosen.is_empty() {
            return Err(AdditionalCostError::SpreeRequiresAtLeastOneMode);
        }
        let mut seen = Vec::with_capacity(choice.spree_modes_chosen.len());
        for &idx in &choice.spree_modes_chosen {
            if idx >= spec.spree_mode_costs.len() {
                return Err(AdditionalCostError::InvalidSpreeMode {
                    index: idx,
                    count: spec.spree_mode_costs.len(),
                });
            }
            if seen.contains(&idx) {
                return Err(AdditionalCostError::DuplicateSpreeMode { index: idx });
            }
            seen.push(idx);
            append_cost_times(&mut symbols, &spec.spree_mode_costs[idx], 1);
        }
    } else if !choice.spree_modes_chosen.is_empty() {
        return Err(AdditionalCostError::MechanicUnavailable { mechanic: "spree" });
    }

    if choice.buyback_paid {
        let Some(buyback) = &spec.buyback_cost else {
            return Err(AdditionalCostError::MechanicUnavailable {
                mechanic: "buyback",
            });
        };
        append_cost_times(&mut symbols, buyback, 1);
    }

    if choice.squad_count > 0 {
        let Some(squad) = &spec.squad_cost else {
            return Err(AdditionalCostError::MechanicUnavailable { mechanic: "squad" });
        };
        append_cost_times(&mut symbols, squad, choice.squad_count);
    }

    let total_cost = ManaCost::new(symbols);
    let total_mana_value = total_cost.mana_value();

    let mut working = *pool;
    if working.spend_cost(&total_cost).is_err() {
        return Err(AdditionalCostError::InsufficientMana { total_mana_value });
    }
    *pool = working;

    Ok(AdditionalCostResolution {
        total_cost,
        total_mana_value,
        resolution_destination: if choice.buyback_paid {
            ZoneKind::Hand
        } else {
            ZoneKind::Graveyard
        },
        squad_token_copies: choice.squad_count,
        all_modes_via_entwine: choice.entwined,
        escalate_multiplier,
        is_kicked: choice.kicked || choice.multikicker_count > 0,
    })
}
