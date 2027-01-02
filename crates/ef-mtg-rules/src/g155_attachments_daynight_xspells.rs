//! Wave G155.2 clean-room rules parity module covering:
//! - Equipment and Aura attachment validation, CR 301.5c creature-equipment detachment,
//!   and CR 704.5m-n SBA unattach / Aura graveyard routing.
//! - Daybound / Nightbound global daytime state transitions and permanent transform sync
//!   (CR 702.145 / CR 730).
//! - X-spells, kicker/multikicker add-ons, alternate costs, generic cost reduction floored
//!   at zero, and on-stack vs off-stack mana value calculation (CR 601.2f / CR 702.33 / CR 107.3).
//! - Concede and multiplayer loss cleanup (CR 104.3a / CR 800.4).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{ObjectId, PlayerId};
use crate::mana::{Color, ManaCost, ManaSymbol};
use crate::random_and_choices::DayNightState;
use crate::stack::Stack;
use crate::state::{GameState, LossReason, PlayerStatus};
use crate::turn::TurnOrder;
use crate::zones::{
    AttachmentKind, AttachmentRegistry, AttachmentUnattachReason, UnattachSba, ZoneKind,
};

// ---------------------------------------------------------------------------
// 1. Equipment / Aura Attachment & SBA Unattach (CR 301.5 / 303.4 / 704.5m-n)
// ---------------------------------------------------------------------------

/// Timing and control context for activating an Equip ability (CR 702.6a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipTimingContext {
    /// Player attempting to activate Equip.
    pub actor: PlayerId,
    /// Active player for the current turn.
    pub active_player: PlayerId,
    /// Controller of the Equipment permanent.
    pub equipment_controller: PlayerId,
    /// Whether the game is in a main phase with an empty stack (sorcery speed).
    pub sorcery_speed: bool,
    /// Whether the Equipment itself is currently a creature (CR 301.5c).
    pub equipment_is_creature: bool,
}

/// Host permanent facts checked when attaching an Equipment or Aura.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachHostSpec {
    /// Host permanent object ID.
    pub host_id: ObjectId,
    /// Whether the host currently exists on the battlefield.
    pub exists: bool,
    /// Whether the host is currently a creature.
    pub is_creature: bool,
    /// Whether the host cannot be targeted/attached due to shroud or protection.
    pub blocked_by_warding: HostBlockReason,
}

/// Reason a host rejects attachment (avoids excessive boolean fields).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HostBlockReason {
    /// Host permits attachment.
    #[default]
    None,
    /// Host has shroud (CR 702.18).
    Shroud,
    /// Host has protection from the attachment source (CR 702.16c/d).
    ProtectionFromSource,
    /// Host has hexproof against an opposing controller (CR 702.11).
    Hexproof,
}

/// Typed errors emitted when an attachment or equip operation is illegal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EquipError {
    /// Only the Equipment's controller may activate Equip.
    #[error("actor {actor} does not control equipment {equipment_id} (controlled by {controller})")]
    NotController {
        equipment_id: ObjectId,
        controller: PlayerId,
        actor: PlayerId,
    },
    /// Equip may only be activated as a sorcery (CR 702.6a).
    #[error("equip ability on {equipment_id} may only be activated at sorcery speed")]
    NotSorcerySpeed { equipment_id: ObjectId },
    /// An Equipment that is also a creature cannot be attached to anything (CR 301.5c).
    #[error("equipment {equipment_id} is a creature and cannot be attached")]
    EquipmentIsCreature { equipment_id: ObjectId },
    /// Cannot attach a permanent to itself (CR 301.5c / CR 303.4f).
    #[error("permanent {object_id} cannot attach to itself")]
    SelfAttachment { object_id: ObjectId },
    /// Host permanent is not on the battlefield.
    #[error("host {host_id} is not on the battlefield")]
    HostMissing { host_id: ObjectId },
    /// Equipment can only attach to a creature permanent (CR 301.5a).
    #[error("host {host_id} is not a creature")]
    HostNotCreature { host_id: ObjectId },
    /// Host cannot receive the attachment due to shroud, hexproof, or protection.
    #[error("host {host_id} rejects attachment due to {reason:?}")]
    HostBlocked {
        host_id: ObjectId,
        reason: HostBlockReason,
    },
}

/// Validates and attaches an Equipment to a host permanent (CR 301.5 / CR 702.6a).
pub fn attach_equipment_checked(
    registry: &mut AttachmentRegistry,
    equipment_id: ObjectId,
    ctx: EquipTimingContext,
    host: AttachHostSpec,
) -> Result<(), EquipError> {
    if ctx.actor != ctx.equipment_controller {
        return Err(EquipError::NotController {
            equipment_id,
            controller: ctx.equipment_controller,
            actor: ctx.actor,
        });
    }
    if ctx.actor != ctx.active_player || !ctx.sorcery_speed {
        return Err(EquipError::NotSorcerySpeed { equipment_id });
    }
    if ctx.equipment_is_creature {
        return Err(EquipError::EquipmentIsCreature { equipment_id });
    }
    if equipment_id == host.host_id {
        return Err(EquipError::SelfAttachment {
            object_id: equipment_id,
        });
    }
    if !host.exists {
        return Err(EquipError::HostMissing {
            host_id: host.host_id,
        });
    }
    if !host.is_creature {
        return Err(EquipError::HostNotCreature {
            host_id: host.host_id,
        });
    }
    if host.blocked_by_warding != HostBlockReason::None {
        return Err(EquipError::HostBlocked {
            host_id: host.host_id,
            reason: host.blocked_by_warding,
        });
    }
    registry
        .attach(equipment_id, host.host_id, AttachmentKind::Equipment)
        .map_err(|_self_err| EquipError::SelfAttachment {
            object_id: equipment_id,
        })
}

/// Validates and attaches an Aura to a host permanent (CR 303.4).
pub fn attach_aura_checked(
    registry: &mut AttachmentRegistry,
    aura_id: ObjectId,
    host: AttachHostSpec,
) -> Result<(), EquipError> {
    if aura_id == host.host_id {
        return Err(EquipError::SelfAttachment { object_id: aura_id });
    }
    if !host.exists {
        return Err(EquipError::HostMissing {
            host_id: host.host_id,
        });
    }
    if host.blocked_by_warding != HostBlockReason::None {
        return Err(EquipError::HostBlocked {
            host_id: host.host_id,
            reason: host.blocked_by_warding,
        });
    }
    registry
        .attach(aura_id, host.host_id, AttachmentKind::Aura)
        .map_err(|_self_err| EquipError::SelfAttachment { object_id: aura_id })
}

/// Input snapshot for CR 704.5m-n and CR 301.5c attachment SBA evaluation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttachmentSbaInput {
    /// Attachment objects currently on the battlefield.
    pub present_attachments: BTreeSet<ObjectId>,
    /// Valid host permanents currently on the battlefield.
    pub valid_hosts: BTreeSet<ObjectId>,
    /// Subset of `valid_hosts` that are currently creatures.
    pub creature_hosts: BTreeSet<ObjectId>,
    /// Subset of `valid_hosts` currently phased out.
    pub phased_out_hosts: BTreeSet<ObjectId>,
    /// Attachments currently blocked by host protection.
    pub protected_attachments: BTreeSet<ObjectId>,
    /// Equipment objects that have become creatures and must detach (CR 301.5c).
    pub creature_equipments: BTreeSet<ObjectId>,
}

/// Structured result of evaluating and applying attachment SBAs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentSbaOutcome {
    /// All SBA detachment records discovered.
    pub detached_sbas: Vec<UnattachSba>,
    /// Aura object IDs that must move to their owners' graveyards (CR 704.5m).
    pub auras_to_graveyard: Vec<ObjectId>,
    /// Equipment object IDs detached that remain on the battlefield (CR 704.5n / CR 301.5c).
    pub equipments_remaining_on_battlefield: Vec<ObjectId>,
}

/// Evaluates and applies CR 704.5m (Aura graveyard), CR 704.5n (Equipment unattach),
/// and CR 301.5c (Equipment-is-creature detachment) against `registry`.
pub fn evaluate_and_apply_attachment_sbas(
    registry: &mut AttachmentRegistry,
    input: &AttachmentSbaInput,
) -> AttachmentSbaOutcome {
    let mut sbas = registry.check_illegal_attachments(
        &input.present_attachments,
        &input.valid_hosts,
        &input.creature_hosts,
        &input.phased_out_hosts,
        &input.protected_attachments,
    );

    let already_flagged: BTreeSet<ObjectId> = sbas.iter().map(|s| s.attachment_id).collect();
    for &eq_id in &input.creature_equipments {
        if already_flagged.contains(&eq_id) {
            continue;
        }
        if let Some(host_id) = registry.host_of(eq_id) {
            sbas.push(UnattachSba {
                attachment_id: eq_id,
                former_host_id: host_id,
                kind: AttachmentKind::Equipment,
                reason: AttachmentUnattachReason::HostNotCreature,
                move_aura_to_graveyard: false,
            });
        }
    }

    let auras_to_graveyard = registry.apply_unattach_sbas(&sbas);
    let equipments_remaining_on_battlefield = sbas
        .iter()
        .filter(|s| {
            s.kind == AttachmentKind::Equipment
                && s.reason != AttachmentUnattachReason::MissingAttachment
        })
        .map(|s| s.attachment_id)
        .collect();

    AttachmentSbaOutcome {
        detached_sbas: sbas,
        auras_to_graveyard,
        equipments_remaining_on_battlefield,
    }
}

/// Convenience query returning `true` iff `attachment_id` is currently attached to `host_id`.
#[must_use]
pub fn is_attached_to(
    registry: &AttachmentRegistry,
    attachment_id: ObjectId,
    host_id: ObjectId,
) -> bool {
    registry.is_attached_to(attachment_id, host_id)
}

// ---------------------------------------------------------------------------
// 2. Daybound / Nightbound & Global Daytime Transitions (CR 702.145 / 730)
// ---------------------------------------------------------------------------

/// Runtime tracking entry for a Daybound/Nightbound permanent synced to global day/night.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayboundPermanent {
    /// Permanent object ID.
    pub object_id: ObjectId,
    /// `false` = Daybound (front) face; `true` = Nightbound (back) face.
    pub is_night_face: bool,
}

/// Outcome returned when global day/night changes or checks a turn transition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayNightTransitionOutcome {
    /// Previous global day/night designation.
    pub previous: DayNightState,
    /// Updated global day/night designation.
    pub next: DayNightState,
    /// Whether the designation actually changed.
    pub changed: bool,
    /// Daybound/Nightbound permanents transformed to match `next`.
    pub transformed_objects: Vec<ObjectId>,
}

/// Deterministic controller for CR 730 global day/night state and CR 702.145 permanent sync.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayNightController {
    state: DayNightState,
    spells_cast_this_turn: u32,
    permanents: Vec<DayboundPermanent>,
}

impl DayNightController {
    /// Creates a new controller starting at [`DayNightState::Neither`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Current global day/night designation.
    #[must_use]
    pub const fn state(&self) -> DayNightState {
        self.state
    }

    /// Number of spells cast by the active player during the current turn.
    #[must_use]
    pub const fn spells_cast_this_turn(&self) -> u32 {
        self.spells_cast_this_turn
    }

    /// Registers a Daybound/Nightbound permanent, syncing its face to the current state.
    pub fn register_permanent(&mut self, object_id: ObjectId) {
        let is_night_face = self.state == DayNightState::Night;
        if let Some(existing) = self
            .permanents
            .iter_mut()
            .find(|p| p.object_id == object_id)
        {
            existing.is_night_face = is_night_face;
        } else {
            self.permanents.push(DayboundPermanent {
                object_id,
                is_night_face,
            });
        }
    }

    /// Returns whether `object_id` is currently on its Nightbound (back) face.
    #[must_use]
    pub fn is_night_face(&self, object_id: ObjectId) -> Option<bool> {
        self.permanents
            .iter()
            .find(|p| p.object_id == object_id)
            .map(|p| p.is_night_face)
    }

    /// Explicitly sets global state to [`DayNightState::Day`] and transforms synced permanents.
    pub fn set_daytime(&mut self) -> DayNightTransitionOutcome {
        self.apply_state(DayNightState::Day)
    }

    /// Explicitly sets global state to [`DayNightState::Night`] and transforms synced permanents.
    pub fn set_nighttime(&mut self) -> DayNightTransitionOutcome {
        self.apply_state(DayNightState::Night)
    }

    /// Records `count` spells cast by the active player during the current turn.
    pub fn record_spells_cast(&mut self, count: u32) {
        self.spells_cast_this_turn = self.spells_cast_this_turn.saturating_add(count);
    }

    /// Evaluates CR 730.2 transition when passing to the next turn and resets spell count.
    ///
    /// - `Day` with `0` spells cast transitions to `Night`.
    /// - `Night` with `>= 2` spells cast transitions to `Day`.
    /// - `Neither` remains `Neither`.
    pub fn advance_turn_check(&mut self) -> DayNightTransitionOutcome {
        let spells = self.spells_cast_this_turn;
        self.spells_cast_this_turn = 0;
        let next = match self.state {
            DayNightState::Day if spells == 0 => DayNightState::Night,
            DayNightState::Night if spells >= 2 => DayNightState::Day,
            other => other,
        };
        self.apply_state(next)
    }

    fn apply_state(&mut self, next: DayNightState) -> DayNightTransitionOutcome {
        let previous = self.state;
        self.state = next;
        let target_night = next == DayNightState::Night;
        let mut transformed_objects = Vec::new();
        if next != DayNightState::Neither {
            for perm in &mut self.permanents {
                if perm.is_night_face != target_night {
                    perm.is_night_face = target_night;
                    transformed_objects.push(perm.object_id);
                }
            }
        }
        DayNightTransitionOutcome {
            previous,
            next,
            changed: previous != next,
            transformed_objects,
        }
    }
}

// ---------------------------------------------------------------------------
// 3. X-Spells, Kicker, Alternate Costs & Cost Reduction (CR 601.2f / 702.33)
// ---------------------------------------------------------------------------

/// Alternate casting cost replacing a spell's base mana cost (CR 118.9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlternateCostKind {
    /// Evoke alternate cost (CR 702.74).
    Evoke(ManaCost),
    /// Dash alternate cost (CR 702.109).
    Dash(ManaCost),
    /// Cast without paying its mana cost.
    FreeCast,
    /// Arbitrary alternate mana cost.
    Custom(ManaCost),
}

impl AlternateCostKind {
    /// Effective base mana cost under this alternate cost.
    #[must_use]
    pub fn as_mana_cost(&self) -> ManaCost {
        match self {
            Self::Evoke(c) | Self::Dash(c) | Self::Custom(c) => c.clone(),
            Self::FreeCast => ManaCost::new(vec![]),
        }
    }
}

/// Complete specification for computing a spell's payable total cost and mana values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellCostSpec {
    /// Printed base mana cost.
    pub base_cost: ManaCost,
    /// Chosen value of `X` (CR 107.3).
    pub x_value: u32,
    /// Optional kicker / multikicker single-payment cost (CR 702.33).
    pub kicker_cost: Option<ManaCost>,
    /// Number of times kicker was paid (0 = unkicked, 1 = kicked, >=2 = multikicked).
    pub kicker_count: u32,
    /// Optional alternate cost replacing `base_cost`.
    pub alternate_cost: Option<AlternateCostKind>,
    /// Additional generic mana tax (e.g. commander tax or sphere effects).
    pub additional_generic: u32,
    /// Generic mana reduction floored at 0 (never reduces colored or colorless pips).
    pub generic_reduction: u32,
}

impl SpellCostSpec {
    /// Creates a plain spell cost spec with no X, kicker, alternate cost, tax, or reduction.
    #[must_use]
    pub fn plain(base_cost: ManaCost) -> Self {
        Self {
            base_cost,
            x_value: 0,
            kicker_cost: None,
            kicker_count: 0,
            alternate_cost: None,
            additional_generic: 0,
            generic_reduction: 0,
        }
    }
}

/// Fully calculated payable mana cost and CR 202.3 mana values for a spell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComputedSpellCost {
    /// Normalized payable mana cost after X, alternate, kicker, taxes, and generic reduction.
    pub payable_cost: ManaCost,
    /// Final generic component after reduction (always `>= 0`).
    pub total_generic: u32,
    /// Required strictly colored mana pips (never reduced by generic reduction).
    pub colored_counts: BTreeMap<Color, u32>,
    /// Required strictly colorless `{C}` pips (never reduced by generic reduction).
    pub colorless_count: u32,
    /// Mana value while on the stack (`X` counts as `x_value`, CR 202.3e).
    pub mana_value_on_stack: u32,
    /// Mana value in all zones other than the stack (`X` counts as `0`, CR 202.3e).
    pub mana_value_off_stack: u32,
    /// Whether an alternate cost replaced the printed base cost.
    pub used_alternate_cost: bool,
}

/// Computes payable total mana cost and on-stack/off-stack mana values (CR 601.2f / CR 202.3e).
#[must_use]
pub fn compute_spell_cost(spec: &SpellCostSpec) -> ComputedSpellCost {
    // Per CR 107.3b, if a spell is cast via an alternate cost that lacks {X}
    // (such as casting without paying its mana cost), X must be 0.
    let alt_lacks_x = spec
        .alternate_cost
        .as_ref()
        .is_some_and(|alt| !alt.as_mana_cost().symbols.contains(&ManaSymbol::VariableX));
    let effective_x = if alt_lacks_x { 0 } else { spec.x_value };

    let mana_value_off_stack = spec.base_cost.mana_value();
    let mana_value_on_stack = spec.base_cost.symbols.iter().copied().fold(0u32, |acc, s| {
        let add = match s {
            ManaSymbol::VariableX => effective_x,
            other => other.mana_value(),
        };
        acc.saturating_add(add)
    });

    let (chosen_base, used_alternate_cost) = match &spec.alternate_cost {
        Some(alt) => (alt.as_mana_cost(), true),
        None => (spec.base_cost.clone(), false),
    };

    let mut total_generic = spec.additional_generic;
    let mut colored_counts: BTreeMap<Color, u32> = BTreeMap::new();
    let mut colorless_count = 0u32;
    let mut extra_symbols = Vec::new();

    accumulate_cost_symbols(
        &chosen_base,
        effective_x,
        1,
        &mut total_generic,
        &mut colored_counts,
        &mut colorless_count,
        &mut extra_symbols,
    );

    if let Some(kicker) = &spec.kicker_cost
        && spec.kicker_count > 0
    {
        accumulate_cost_symbols(
            kicker,
            effective_x,
            spec.kicker_count,
            &mut total_generic,
            &mut colored_counts,
            &mut colorless_count,
            &mut extra_symbols,
        );
    }

    // Generic reduction floors strictly at 0 and NEVER reduces colored or colorless symbols.
    total_generic = total_generic.saturating_sub(spec.generic_reduction);

    let mut symbols = Vec::new();
    if total_generic > 0 {
        symbols.push(ManaSymbol::Generic(total_generic));
    }
    for _ in 0..colorless_count {
        symbols.push(ManaSymbol::Colorless);
    }
    for color in Color::ALL {
        let n = colored_counts.get(&color).copied().unwrap_or(0);
        for _ in 0..n {
            symbols.push(ManaSymbol::Colored(color));
        }
    }
    symbols.extend(extra_symbols);

    ComputedSpellCost {
        payable_cost: ManaCost::new(symbols),
        total_generic,
        colored_counts,
        colorless_count,
        mana_value_on_stack,
        mana_value_off_stack,
        used_alternate_cost,
    }
}

fn accumulate_cost_symbols(
    cost: &ManaCost,
    x_value: u32,
    multiplier: u32,
    total_generic: &mut u32,
    colored_counts: &mut BTreeMap<Color, u32>,
    colorless_count: &mut u32,
    extra_symbols: &mut Vec<ManaSymbol>,
) {
    for &sym in &cost.symbols {
        match sym {
            ManaSymbol::Generic(n) => {
                *total_generic = total_generic.saturating_add(n.saturating_mul(multiplier));
            }
            ManaSymbol::VariableX => {
                *total_generic = total_generic.saturating_add(x_value.saturating_mul(multiplier));
            }
            ManaSymbol::Colorless => {
                *colorless_count = colorless_count.saturating_add(multiplier);
            }
            ManaSymbol::Colored(color) => {
                let slot = colored_counts.entry(color).or_insert(0);
                *slot = slot.saturating_add(multiplier);
            }
            other @ (ManaSymbol::Hybrid(_, _) | ManaSymbol::Phyrexian(_)) => {
                for _ in 0..multiplier {
                    extra_symbols.push(other);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 4. Concede & Multiplayer Loss Cleanup (CR 104.3a / CR 800.4)
// ---------------------------------------------------------------------------

/// Summary of state mutations produced when a player concedes (CR 104.3a / CR 800.4a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConcedeOutcome {
    /// Player who conceded.
    pub conceded_player: PlayerId,
    /// Owned permanents removed from the battlefield.
    pub removed_owned_permanents: Vec<ObjectId>,
    /// Stack entries controlled by the conceding player that ceased to exist.
    pub removed_stack_items: Vec<ObjectId>,
    /// Borrowed permanents whose control reverted to their owners (`(object_id, owner)`).
    pub reverted_to_owners: Vec<(ObjectId, PlayerId)>,
    /// Active player immediately after concede cleanup (skipping the eliminated seat).
    pub next_active_player: Option<PlayerId>,
}

/// Executes a CR 104.3a concession and CR 800.4a multiplayer cleanup across `state`, `stack`,
/// and `turn_order`:
/// - Marks the player's status as `PlayerStatus::Lost(LossReason::Conceded)` and eliminated.
/// - Advances the turn if the conceding player was active.
/// - Removes all permanents owned by the player (and detaches any attachments).
/// - Reverts any non-owned permanents controlled by the player back to their owners.
/// - Removes all stack items controlled by the player while preserving LIFO order.
pub fn concede_player(
    state: &mut GameState,
    stack: &mut Stack,
    turn_order: &mut TurnOrder,
    player: PlayerId,
) -> ConcedeOutcome {
    if let Some(p_state) = state.players.get_mut(&player) {
        p_state.status = PlayerStatus::Lost(LossReason::Conceded);
    }

    let was_active = turn_order.active_player() == player;
    turn_order.mark_eliminated(player);
    let next_active_player = if was_active {
        turn_order.advance_turn()
    } else if turn_order.apnap_order().is_empty() {
        None
    } else {
        Some(turn_order.active_player())
    };

    let mut removed_owned_permanents = Vec::new();
    let mut reverted_to_owners = Vec::new();
    let ids: Vec<ObjectId> = state.permanents.keys().copied().collect();

    for oid in ids {
        let Some(perm) = state.permanents.get(&oid) else {
            continue;
        };
        if perm.owner == player {
            removed_owned_permanents.push(oid);
        } else if perm.controller == player {
            reverted_to_owners.push((oid, perm.owner));
        }
    }

    for &oid in &removed_owned_permanents {
        let _ = state.permanents.remove(&oid);
        let _ = state.attacking_objects.remove(&oid);
        let _ = state.blitzed.remove(&oid);
        let _ = state.battles.remove(&oid);
        for zone in state.zones.values_mut() {
            if zone.kind() == ZoneKind::Battlefield {
                let _ = zone.remove(oid);
            }
        }
        let attached = state.attachments.attachments_on(oid);
        for att_id in attached {
            let _ = state.attachments.unattach(att_id);
        }
        let _ = state.attachments.unattach(oid);
    }

    for &(oid, owner) in &reverted_to_owners {
        if let Some(perm) = state.permanents.get_mut(&oid) {
            perm.controller = owner;
        }
        let owner_bf_id = state
            .zones
            .iter()
            .find(|(_, z)| z.kind() == ZoneKind::Battlefield && z.owner() == Some(owner))
            .map(|(zid, _)| *zid);
        if let Some(target_bf) = owner_bf_id {
            for (zid, zone) in &mut state.zones {
                if zone.kind() == ZoneKind::Battlefield && *zid != target_bf {
                    let _ = zone.remove(oid);
                }
            }
            if let Some(zone) = state.zones.get_mut(&target_bf)
                && !zone.contains(oid)
            {
                zone.push_top(oid);
            }
        }
    }

    let removed_stack_items = stack
        .remove_by_player(player)
        .into_iter()
        .map(|it| it.id)
        .collect();

    ConcedeOutcome {
        conceded_player: player,
        removed_owned_permanents,
        removed_stack_items,
        reverted_to_owners,
        next_active_player,
    }
}
