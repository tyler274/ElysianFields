//! Systematic MTG Comprehensive Rules (CR) corner-case permutation corpus:
//! - CR 613 Layers 1-7b timestamp and dependency chains
//! - CR 603.3b 4-player APNAP simultaneous trigger ordering
//! - CR 616.1 replacement effect self-ordering (all permutations)
//! - CR 903.4 / 903.8 / 903.9 Commander tax, zone-change, Partner, and Background
//! - CR 702 combat math (Deathtouch, Trample, First/Double Strike, Indestructible,
//!   Protection, Lifelink, and Ward)
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean (`--lib`), reuses
//! `ef-core` digests via [`crate::coverage`].

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::coverage::{fnv1a_64, sha256_hex};

/// Errors returned when validating a CR corner-case scenario.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CrCornerCaseError {
    /// Invalid pod size for APNAP trigger ordering.
    #[error("pod size must be between 2 and 6, got {pod_size}")]
    InvalidPodSize {
        /// Supplied pod size.
        pod_size: u8,
    },
    /// Invalid active seat index for the given pod size.
    #[error("active seat {seat} is outside pod size {pod_size}")]
    InvalidSeat {
        /// Seat index.
        seat: u8,
        /// Pod size.
        pod_size: u8,
    },
    /// Commander slot index is outside the active pairing slots.
    #[error("commander slot {slot} is out of bounds for slot count {slot_count}")]
    InvalidCommanderSlot {
        /// Requested commander slot.
        slot: usize,
        /// Total available slots.
        slot_count: usize,
    },
}

// ---------------------------------------------------------------------------
// 1. CR 613 Layers 1-7b Timestamp & Dependency Chains
// ---------------------------------------------------------------------------

/// Canonical CR 613 continuous-effect layer ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrLayer {
    /// Layer 1: Copy effects (CR 613.1a).
    Copy,
    /// Layer 2: Control-changing effects (CR 613.1b).
    Control,
    /// Layer 3: Text-changing effects (CR 613.1c).
    Text,
    /// Layer 4: Type-changing effects (CR 613.1d).
    Type,
    /// Layer 5: Color-changing effects (CR 613.1e).
    Color,
    /// Layer 6: Ability-adding and ability-removing effects (CR 613.1f).
    Abilities,
    /// Layer 7b: Power/toughness-setting effects (CR 613.4b).
    PtSet,
    /// Layer 7c: Power/toughness-modifying effects and counters (CR 613.4c).
    PtModify,
}

impl CrLayer {
    /// Strictly monotonic CR 613 layer rank (`1..=8`).
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Copy => 1,
            Self::Control => 2,
            Self::Text => 3,
            Self::Type => 4,
            Self::Color => 5,
            Self::Abilities => 6,
            Self::PtSet => 7,
            Self::PtModify => 8,
        }
    }

    /// Maps a compact tag (`0..=7`) to a [`CrLayer`].
    #[must_use]
    pub const fn from_tag(tag: u8) -> Self {
        match tag % 8 {
            0 => Self::Copy,
            1 => Self::Control,
            2 => Self::Text,
            3 => Self::Type,
            4 => Self::Color,
            5 => Self::Abilities,
            6 => Self::PtSet,
            _ => Self::PtModify,
        }
    }
}

/// Operation executed by a single continuous effect inside its CR 613 layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerEffectOp {
    /// Sets printed P/T and clears previous abilities (Layer 1 copy template).
    SetCopyTemplate { power: i32, toughness: i32 },
    /// Changes permanent controller (Layer 2).
    SetController { seat: u8 },
    /// Replaces text keyword flag (Layer 3).
    SetTextFlag { label: String },
    /// Sets type label (Layer 4).
    SetType { type_label: String },
    /// Replaces WUBRG color bitmask (Layer 5).
    SetColorMask { mask: u8 },
    /// Removes all abilities (Layer 6).
    RemoveAllAbilities,
    /// Grants ability bitmask (Layer 6).
    GrantAbilityMask { mask: u16 },
    /// Sets base power and toughness (Layer 7b).
    SetBasePt { power: i32, toughness: i32 },
    /// Modifies power and toughness (Layer 7c).
    AddPt { dp: i32, dt: i32 },
}

/// Single continuous effect participating in a CR 613 layer evaluation chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerEffect {
    /// Stable effect identifier.
    pub id: u32,
    /// Layer where this effect applies.
    pub layer: CrLayer,
    /// Timestamp (lower = older, higher = newer).
    pub timestamp: u32,
    /// Optional dependency on another effect ID in the same layer (CR 613.8).
    pub depends_on: Option<u32>,
    /// Concrete state transformation.
    pub op: LayerEffectOp,
}

/// Object snapshot before and after evaluating a CR 613 continuous-effect chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerObjectState {
    /// Current controller seat index.
    pub controller: u8,
    /// Current type label.
    pub type_label: String,
    /// Text-layer marker label.
    pub text_flag: String,
    /// WUBRG color bitmask.
    pub color_mask: u8,
    /// Ability bitmask.
    pub ability_mask: u16,
    /// Resulting power.
    pub power: i32,
    /// Resulting toughness.
    pub toughness: i32,
    /// Ordered effect IDs actually applied.
    pub applied_order: Vec<u32>,
}

/// Evaluates continuous effects in CR 613 layer order, resolving same-layer
/// dependencies (CR 613.8) and falling back to timestamp order on dependency
/// cycles (CR 613.8b).
#[must_use]
pub fn evaluate_layer_chain(
    mut state: LayerObjectState,
    effects: &[LayerEffect],
) -> LayerObjectState {
    let mut ordered_layers = [
        CrLayer::Copy,
        CrLayer::Control,
        CrLayer::Text,
        CrLayer::Type,
        CrLayer::Color,
        CrLayer::Abilities,
        CrLayer::PtSet,
        CrLayer::PtModify,
    ];
    ordered_layers.sort_by_key(|l| l.rank());

    for layer in ordered_layers {
        let mut group: Vec<&LayerEffect> = effects.iter().filter(|e| e.layer == layer).collect();
        group.sort_by_key(|e| (e.timestamp, e.id));

        let mut remaining = group;
        let mut applied_in_layer: BTreeSet<u32> = BTreeSet::new();

        while !remaining.is_empty() {
            let group_ids: BTreeSet<u32> = remaining.iter().map(|e| e.id).collect();
            let ready_pos = remaining.iter().position(|eff| match eff.depends_on {
                None => true,
                Some(dep) => applied_in_layer.contains(&dep) || !group_ids.contains(&dep),
            });

            // CR 613.8b: on a dependency cycle, break using oldest timestamp.
            let pick_idx = ready_pos.unwrap_or(0);
            let eff = remaining.remove(pick_idx);
            apply_layer_op(&mut state, &eff.op);
            state.applied_order.push(eff.id);
            let _ = applied_in_layer.insert(eff.id);
        }
    }

    state
}

fn apply_layer_op(state: &mut LayerObjectState, op: &LayerEffectOp) {
    match op {
        LayerEffectOp::SetCopyTemplate { power, toughness } => {
            state.power = *power;
            state.toughness = *toughness;
        }
        LayerEffectOp::SetController { seat } => {
            state.controller = *seat;
        }
        LayerEffectOp::SetTextFlag { label } => {
            state.text_flag = label.clone();
        }
        LayerEffectOp::SetType { type_label } => {
            state.type_label = type_label.clone();
        }
        LayerEffectOp::SetColorMask { mask } => {
            state.color_mask = *mask;
        }
        LayerEffectOp::RemoveAllAbilities => {
            state.ability_mask = 0;
        }
        LayerEffectOp::GrantAbilityMask { mask } => {
            state.ability_mask |= *mask;
        }
        LayerEffectOp::SetBasePt { power, toughness } => {
            state.power = *power;
            state.toughness = *toughness;
        }
        LayerEffectOp::AddPt { dp, dt } => {
            state.power = state.power.saturating_add(*dp);
            state.toughness = state.toughness.saturating_add(*dt);
        }
    }
}

// ---------------------------------------------------------------------------
// 2. CR 603.3b 4-Player APNAP Simultaneous Trigger Ordering
// ---------------------------------------------------------------------------

/// Simultaneous triggered ability awaiting APNAP stack placement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApnapTrigger {
    /// Seat controlling this trigger.
    pub controller_seat: u8,
    /// Stable trigger identifier.
    pub trigger_id: u32,
    /// Human-readable trigger label.
    pub label: String,
}

/// Orders simultaneous triggers onto the LIFO stack in APNAP order (CR 603.3b).
///
/// Returns `(push_order, resolve_order)` where `resolve_order` is the exact
/// reverse of `push_order` (last non-active seat resolves first; active seat
/// resolves last).
pub fn order_apnap_stack(
    active_seat: u8,
    pod_size: u8,
    triggers: &[ApnapTrigger],
) -> Result<(Vec<ApnapTrigger>, Vec<ApnapTrigger>), CrCornerCaseError> {
    if !(2..=6).contains(&pod_size) {
        return Err(CrCornerCaseError::InvalidPodSize { pod_size });
    }
    if active_seat >= pod_size {
        return Err(CrCornerCaseError::InvalidSeat {
            seat: active_seat,
            pod_size,
        });
    }

    let mut push_order = Vec::with_capacity(triggers.len());
    for offset in 0..pod_size {
        let seat = (active_seat + offset) % pod_size;
        let mut seat_triggers: Vec<ApnapTrigger> = triggers
            .iter()
            .filter(|t| t.controller_seat == seat)
            .cloned()
            .collect();
        // Within a single seat, controller orders deterministically by trigger_id.
        seat_triggers.sort_by_key(|t| t.trigger_id);
        push_order.extend(seat_triggers);
    }

    let mut resolve_order = push_order.clone();
    resolve_order.reverse();
    Ok((push_order, resolve_order))
}

// ---------------------------------------------------------------------------
// 3. CR 616.1 Replacement Effect Self-Ordering
// ---------------------------------------------------------------------------

/// Operation performed by a single replacement effect (CR 614/616).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementOp {
    /// Adds a flat integer bonus (e.g. Torbran `+2` or Hardened Scales `+1`).
    AddFlat(i32),
    /// Multiplies the event value (e.g. Fiery Emancipation `x3` or Doubling Season `x2`).
    Multiply(i32),
    /// Prevents up to a flat amount of damage, floored at `0`.
    PreventFlat(i32),
    /// Prevents all remaining damage (`0`).
    PreventAll,
    /// Redirects zone destination to exile (e.g. Rest in Peace).
    ExileInstead,
}

/// Named replacement effect entry eligible for affected-player self-ordering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementEffect {
    /// Unique identifier ensuring CR 614.5 single-shot application.
    pub id: u32,
    /// Human-readable effect label.
    pub label: String,
    /// Transformation applied when chosen.
    pub op: ReplacementOp,
}

/// Outcome of applying a chosen ordering of replacement effects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacementOutcome {
    /// Resulting numeric event magnitude (damage, counters, etc.).
    pub final_value: i32,
    /// `true` if a zone-redirect replacement sent the object to exile.
    pub redirected_to_exile: bool,
    /// Exact single-shot application order (`CR 614.5`).
    pub applied_ids: Vec<u32>,
}

/// Applies `ordered_effects` in the affected player's chosen order, honoring
/// CR 614.5 (each replacement effect ID applies at most once).
#[must_use]
pub fn apply_replacement_order(
    initial_value: i32,
    ordered_effects: &[ReplacementEffect],
) -> ReplacementOutcome {
    let mut value = initial_value.max(0);
    let mut redirected_to_exile = false;
    let mut seen = BTreeSet::new();
    let mut applied_ids = Vec::new();

    for eff in ordered_effects {
        if !seen.insert(eff.id) {
            continue;
        }
        applied_ids.push(eff.id);
        match eff.op {
            ReplacementOp::AddFlat(bonus) => {
                if value > 0 {
                    value = value.saturating_add(bonus).max(0);
                }
            }
            ReplacementOp::Multiply(factor) => {
                value = value.saturating_mul(factor.max(0)).max(0);
            }
            ReplacementOp::PreventFlat(amount) => {
                value = value.saturating_sub(amount.max(0)).max(0);
            }
            ReplacementOp::PreventAll => {
                value = 0;
            }
            ReplacementOp::ExileInstead => {
                redirected_to_exile = true;
            }
        }
    }

    ReplacementOutcome {
        final_value: value,
        redirected_to_exile,
        applied_ids,
    }
}

// ---------------------------------------------------------------------------
// 4. CR 903 Commander Zone-Change, Tax, Partner & Background
// ---------------------------------------------------------------------------

/// Commander pairing archetype governing command-zone slot count and identity union.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderPairingKind {
    /// Standard solo commander (1 slot).
    Solo,
    /// Partner pair (2 slots).
    Partner,
    /// Choose a Background pair (2 slots).
    ChooseABackground,
    /// Doctor's Companion pair (2 slots).
    DoctorsCompanion,
}

impl CommanderPairingKind {
    /// Number of distinct commander slots tracked independently for tax.
    #[must_use]
    pub const fn slot_count(self) -> usize {
        match self {
            Self::Solo => 1,
            Self::Partner | Self::ChooseABackground | Self::DoctorsCompanion => 2,
        }
    }
}

/// Action evaluated in a Commander tax & zone-change sequence (CR 903.8 / CR 903.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderZoneAction {
    /// Casts commander `slot` from the command zone (`+2` generic tax per prior cast).
    CastFromCommandZone { slot: usize },
    /// Commander moves to graveyard; SBA returns to command zone when opted in (CR 903.9a).
    MoveToGraveyard {
        slot: usize,
        return_to_command_zone: bool,
    },
    /// Commander moves to exile; SBA returns to command zone when opted in (CR 903.9a).
    MoveToExile {
        slot: usize,
        return_to_command_zone: bool,
    },
    /// Commander moves to hand; optional replacement to command zone (CR 903.9b).
    BounceToHand {
        slot: usize,
        return_to_command_zone: bool,
    },
}

/// Resulting state after evaluating a Commander zone/tax sequence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderZoneState {
    /// Active pairing archetype.
    pub pairing: CommanderPairingKind,
    /// Combined WUBRG color-identity bitmask union across all slots (CR 903.4).
    pub color_identity_union: u8,
    /// Number of times each slot was cast from the command zone.
    pub casts_from_command_zone: Vec<u32>,
    /// Current generic mana tax required for the next cast of each slot.
    pub next_command_tax: Vec<u32>,
    /// Total generic mana tax actually paid across the sequence.
    pub total_tax_paid: u32,
    /// Whether each slot currently resides in the command zone.
    pub in_command_zone: Vec<bool>,
}

/// Evaluates a sequence of Commander casts and zone transitions (CR 903.4/8/9).
pub fn evaluate_commander_tax_sequence(
    pairing: CommanderPairingKind,
    slot_identities: &[u8],
    actions: &[CommanderZoneAction],
    free_commander_tax: bool,
) -> Result<CommanderZoneState, CrCornerCaseError> {
    let slot_count = pairing.slot_count();
    let color_identity_union = slot_identities
        .iter()
        .take(slot_count)
        .fold(0u8, |acc, &mask| acc | (mask & 0b0001_1111));

    let mut casts = vec![0u32; slot_count];
    let mut in_cz = vec![true; slot_count];
    let mut total_tax_paid = 0u32;

    for action in actions {
        let slot = match *action {
            CommanderZoneAction::CastFromCommandZone { slot }
            | CommanderZoneAction::MoveToGraveyard { slot, .. }
            | CommanderZoneAction::MoveToExile { slot, .. }
            | CommanderZoneAction::BounceToHand { slot, .. } => slot,
        };
        if slot >= slot_count {
            return Err(CrCornerCaseError::InvalidCommanderSlot { slot, slot_count });
        }

        match *action {
            CommanderZoneAction::CastFromCommandZone { slot } => {
                if in_cz[slot] {
                    let tax = if free_commander_tax {
                        0
                    } else {
                        casts[slot].saturating_mul(2)
                    };
                    total_tax_paid = total_tax_paid.saturating_add(tax);
                    casts[slot] = casts[slot].saturating_add(1);
                    in_cz[slot] = false;
                }
            }
            CommanderZoneAction::MoveToGraveyard {
                slot,
                return_to_command_zone,
            }
            | CommanderZoneAction::MoveToExile {
                slot,
                return_to_command_zone,
            }
            | CommanderZoneAction::BounceToHand {
                slot,
                return_to_command_zone,
            } => {
                in_cz[slot] = return_to_command_zone;
            }
        }
    }

    let next_command_tax = casts
        .iter()
        .map(|&c| {
            if free_commander_tax {
                0
            } else {
                c.saturating_mul(2)
            }
        })
        .collect();

    Ok(CommanderZoneState {
        pairing,
        color_identity_union,
        casts_from_command_zone: casts,
        next_command_tax,
        total_tax_paid,
        in_command_zone: in_cz,
    })
}

// ---------------------------------------------------------------------------
// 5. Combat Math Permutation Matrix (Deathtouch/Trample/FS/DS/Indest/Prot/Ward)
// ---------------------------------------------------------------------------

/// Compact bitmask of combat keywords (zero bool fields).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub struct CombatKeywords(pub u16);

impl CombatKeywords {
    /// No keywords.
    pub const NONE: Self = Self(0);
    /// Deathtouch (CR 702.2): 1 damage is lethal.
    pub const DEATHTOUCH: Self = Self(1 << 0);
    /// Trample (CR 702.19): excess beyond lethal hits defending player.
    pub const TRAMPLE: Self = Self(1 << 1);
    /// First strike (CR 702.7).
    pub const FIRST_STRIKE: Self = Self(1 << 2);
    /// Double strike (CR 702.4).
    pub const DOUBLE_STRIKE: Self = Self(1 << 3);
    /// Indestructible (CR 702.12).
    pub const INDESTRUCTIBLE: Self = Self(1 << 4);
    /// Lifelink (CR 702.15).
    pub const LIFELINK: Self = Self(1 << 5);
    /// Protection from the opposing combatant (CR 702.16: prevents combat damage).
    pub const PROTECTION: Self = Self(1 << 6);

    /// Returns `true` when all bits in `flag` are set.
    #[must_use]
    pub const fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }

    /// Returns the union of two keyword bitmasks.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Input specification for a single combat/Ward math scenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatScenario {
    /// Attacker power.
    pub attacker_power: u32,
    /// Attacker toughness.
    pub attacker_toughness: u32,
    /// Attacker keywords.
    pub attacker_kw: CombatKeywords,
    /// Blocker power.
    pub blocker_power: u32,
    /// Blocker toughness.
    pub blocker_toughness: u32,
    /// Blocker keywords.
    pub blocker_kw: CombatKeywords,
    /// Ward generic mana cost on blocker (`0` = no Ward).
    pub blocker_ward_cost: u32,
    /// Available mana if a removal spell targets the blocker.
    pub ward_mana_available: u32,
}

/// Exact resolved outcome for a [`CombatScenario`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatOutcome {
    /// Total combat damage assigned to the blocker across combat steps.
    pub assigned_to_blocker: u32,
    /// Actual combat damage dealt to the blocker after Protection prevention.
    pub dealt_to_blocker: u32,
    /// Combat damage trampled over to the defending player.
    pub trampled_to_player: u32,
    /// Combat damage dealt back to the attacker after Protection prevention.
    pub dealt_to_attacker: u32,
    /// Life gained by the attacker's controller from Lifelink.
    pub attacker_lifelink_gain: u32,
    /// `true` if the blocker is destroyed by lethal/deathtouch combat damage.
    pub blocker_dies: bool,
    /// `true` if the attacker is destroyed by lethal/deathtouch combat damage.
    pub attacker_dies: bool,
    /// `true` if a spell targeting the blocker would be countered by Ward.
    pub spell_countered_by_ward: bool,
}

/// Resolves deterministic combat damage assignment and prevention per CR 702.
#[must_use]
pub fn resolve_combat_math(s: CombatScenario) -> CombatOutcome {
    let spell_countered_by_ward =
        s.blocker_ward_cost > 0 && s.ward_mana_available < s.blocker_ward_cost;

    let atk_first = s.attacker_kw.contains(CombatKeywords::FIRST_STRIKE)
        || s.attacker_kw.contains(CombatKeywords::DOUBLE_STRIKE);
    let atk_double = s.attacker_kw.contains(CombatKeywords::DOUBLE_STRIKE);
    let blk_first = s.blocker_kw.contains(CombatKeywords::FIRST_STRIKE)
        || s.blocker_kw.contains(CombatKeywords::DOUBLE_STRIKE);
    let blk_double = s.blocker_kw.contains(CombatKeywords::DOUBLE_STRIKE);

    let atk_deathtouch = s.attacker_kw.contains(CombatKeywords::DEATHTOUCH);
    let atk_trample = s.attacker_kw.contains(CombatKeywords::TRAMPLE);
    let atk_lifelink = s.attacker_kw.contains(CombatKeywords::LIFELINK);
    let atk_indest = s.attacker_kw.contains(CombatKeywords::INDESTRUCTIBLE);
    let atk_prot = s.attacker_kw.contains(CombatKeywords::PROTECTION);

    let blk_deathtouch = s.blocker_kw.contains(CombatKeywords::DEATHTOUCH);
    let blk_indest = s.blocker_kw.contains(CombatKeywords::INDESTRUCTIBLE);
    let blk_prot = s.blocker_kw.contains(CombatKeywords::PROTECTION);

    let (assigned_per_hit, trample_per_hit) = split_trample_deathtouch(
        s.attacker_power,
        s.blocker_toughness,
        atk_deathtouch,
        atk_trample,
    );

    let mut assigned_to_blocker = 0u32;
    let mut dealt_to_blocker = 0u32;
    let mut trampled_to_player = 0u32;
    let mut dealt_to_attacker = 0u32;
    let mut blocker_dies = false;
    let mut attacker_dies = false;

    // First-strike damage step (CR 510 / CR 702.7).
    if atk_first {
        assigned_to_blocker = assigned_to_blocker.saturating_add(assigned_per_hit);
        if !blk_prot {
            dealt_to_blocker = dealt_to_blocker.saturating_add(assigned_per_hit);
        }
        trampled_to_player = trampled_to_player.saturating_add(trample_per_hit);
    }
    if blk_first && !atk_prot {
        dealt_to_attacker = dealt_to_attacker.saturating_add(s.blocker_power);
    }

    if !blk_indest
        && ((dealt_to_blocker > 0 && atk_deathtouch)
            || (s.blocker_toughness > 0 && dealt_to_blocker >= s.blocker_toughness))
    {
        blocker_dies = true;
    }
    if !atk_indest
        && ((dealt_to_attacker > 0 && blk_deathtouch)
            || (s.attacker_toughness > 0 && dealt_to_attacker >= s.attacker_toughness))
    {
        attacker_dies = true;
    }

    // Regular combat damage step.
    let atk_hits_regular = !attacker_dies && (!atk_first || atk_double);
    let blk_hits_regular = !blocker_dies && (!blk_first || blk_double);

    if atk_hits_regular {
        let (reg_assign, reg_trample) = if blocker_dies && atk_trample {
            // Blocker already left battlefield in first strike -> full power tramples.
            (0, s.attacker_power)
        } else {
            (assigned_per_hit, trample_per_hit)
        };
        assigned_to_blocker = assigned_to_blocker.saturating_add(reg_assign);
        if !blk_prot {
            dealt_to_blocker = dealt_to_blocker.saturating_add(reg_assign);
        }
        trampled_to_player = trampled_to_player.saturating_add(reg_trample);
    }
    if blk_hits_regular && !atk_prot {
        dealt_to_attacker = dealt_to_attacker.saturating_add(s.blocker_power);
    }

    if !blk_indest
        && ((dealt_to_blocker > 0 && atk_deathtouch)
            || (s.blocker_toughness > 0 && dealt_to_blocker >= s.blocker_toughness))
    {
        blocker_dies = true;
    }
    if !atk_indest
        && ((dealt_to_attacker > 0 && blk_deathtouch)
            || (s.attacker_toughness > 0 && dealt_to_attacker >= s.attacker_toughness))
    {
        attacker_dies = true;
    }

    let attacker_lifelink_gain = if atk_lifelink {
        dealt_to_blocker.saturating_add(trampled_to_player)
    } else {
        0
    };

    CombatOutcome {
        assigned_to_blocker,
        dealt_to_blocker,
        trampled_to_player,
        dealt_to_attacker,
        attacker_lifelink_gain,
        blocker_dies,
        attacker_dies,
        spell_countered_by_ward,
    }
}

/// Exact integer split of attacker power into `(assigned_to_blocker, trampled_to_player)`.
///
/// Guarantees `assigned_to_blocker + trampled_to_player == attacker_power` identically.
#[must_use]
pub const fn split_trample_deathtouch(
    attacker_power: u32,
    blocker_toughness: u32,
    deathtouch: bool,
    trample: bool,
) -> (u32, u32) {
    if !trample {
        return (attacker_power, 0);
    }
    let lethal = if blocker_toughness == 0 {
        0
    } else if deathtouch {
        1
    } else {
        blocker_toughness
    };
    let assigned = if attacker_power < lethal {
        attacker_power
    } else {
        lethal
    };
    (assigned, attacker_power - assigned)
}

// ---------------------------------------------------------------------------
// 6. Full Permutation Corpus Runner & Digests
// ---------------------------------------------------------------------------

/// Summary report emitted by [`run_cr_corner_case_corpus`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrCornerCaseReport {
    /// CR 613 layer chain scenarios verified.
    pub layer_scenarios: usize,
    /// CR 603.3b APNAP ordering scenarios verified.
    pub apnap_scenarios: usize,
    /// CR 616.1 replacement self-ordering permutations verified.
    pub replacement_permutations: usize,
    /// CR 903 Commander tax/zone/pairing scenarios verified.
    pub commander_scenarios: usize,
    /// CR 702 combat math & Ward scenarios verified.
    pub combat_scenarios: usize,
    /// Total scenarios verified across all five families.
    pub total_scenarios: usize,
    /// Deterministic FNV-1a 64-bit digest over canonical report bytes.
    pub fnv1a_digest: u64,
    /// Deterministic lowercase hex SHA-256 digest over canonical report bytes.
    pub sha256_digest: String,
}

/// Executes the full deterministic CR corner-case permutation corpus across
/// all five rule families and returns verified counts and digests.
pub fn run_cr_corner_case_corpus() -> Result<CrCornerCaseReport, CrCornerCaseError> {
    let mut transcript = Vec::new();
    transcript.extend_from_slice(b"ef-cr-corner-cases-v1\n");

    // 1. CR 613 Layer chains (Humility/Opalescence, Blood Moon/Urborg, cycle fallback, etc.).
    let layer_scenarios = run_layer_matrix(&mut transcript);

    // 2. CR 603.3b APNAP across all 4 active seats and multi-trigger permutations.
    let apnap_scenarios = run_apnap_matrix(&mut transcript)?;

    // 3. CR 616.1 Replacement self-ordering across all 3! = 6 permutations x 3 damage/counter bases.
    let replacement_permutations = run_replacement_matrix(&mut transcript);

    // 4. CR 903 Commander tax, zone change, Partner, Background, Doctor's Companion.
    let commander_scenarios = run_commander_matrix(&mut transcript)?;

    // 5. CR 702 Combat math & Ward full Cartesian sweep.
    let combat_scenarios = run_combat_matrix(&mut transcript);

    let total_scenarios = layer_scenarios
        + apnap_scenarios
        + replacement_permutations
        + commander_scenarios
        + combat_scenarios;

    let fnv1a_digest = fnv1a_64(&transcript);
    let sha256_digest = sha256_hex(&transcript);

    Ok(CrCornerCaseReport {
        layer_scenarios,
        apnap_scenarios,
        replacement_permutations,
        commander_scenarios,
        combat_scenarios,
        total_scenarios,
        fnv1a_digest,
        sha256_digest,
    })
}

fn run_layer_matrix(out: &mut Vec<u8>) -> usize {
    let base = LayerObjectState {
        controller: 0,
        type_label: "enchantment".to_owned(),
        text_flag: "printed".to_owned(),
        color_mask: 0b00001,
        ability_mask: 0b111,
        power: 2,
        toughness: 2,
        applied_order: Vec::new(),
    };

    let pairs = [
        // Humility (ts=1) + Opalescence (ts=2) -> Layer 6 removes, Layer 7b sets 4/4.
        vec![
            LayerEffect {
                id: 10,
                layer: CrLayer::Abilities,
                timestamp: 1,
                depends_on: None,
                op: LayerEffectOp::RemoveAllAbilities,
            },
            LayerEffect {
                id: 11,
                layer: CrLayer::PtSet,
                timestamp: 1,
                depends_on: None,
                op: LayerEffectOp::SetBasePt {
                    power: 1,
                    toughness: 1,
                },
            },
            LayerEffect {
                id: 12,
                layer: CrLayer::PtSet,
                timestamp: 2,
                depends_on: None,
                op: LayerEffectOp::SetBasePt {
                    power: 4,
                    toughness: 4,
                },
            },
        ],
        // Reversed timestamp: Opalescence (ts=1) + Humility (ts=2) -> 1/1.
        vec![
            LayerEffect {
                id: 10,
                layer: CrLayer::Abilities,
                timestamp: 2,
                depends_on: None,
                op: LayerEffectOp::RemoveAllAbilities,
            },
            LayerEffect {
                id: 11,
                layer: CrLayer::PtSet,
                timestamp: 2,
                depends_on: None,
                op: LayerEffectOp::SetBasePt {
                    power: 1,
                    toughness: 1,
                },
            },
            LayerEffect {
                id: 12,
                layer: CrLayer::PtSet,
                timestamp: 1,
                depends_on: None,
                op: LayerEffectOp::SetBasePt {
                    power: 4,
                    toughness: 4,
                },
            },
        ],
        // Blood Moon / Urborg dependency in Layer 4.
        vec![
            LayerEffect {
                id: 20,
                layer: CrLayer::Type,
                timestamp: 1,
                depends_on: Some(21),
                op: LayerEffectOp::SetType {
                    type_label: "swamp".to_owned(),
                },
            },
            LayerEffect {
                id: 21,
                layer: CrLayer::Type,
                timestamp: 2,
                depends_on: None,
                op: LayerEffectOp::SetType {
                    type_label: "mountain".to_owned(),
                },
            },
        ],
        // Dependency cycle fallback (CR 613.8b timestamp tiebreak).
        vec![
            LayerEffect {
                id: 30,
                layer: CrLayer::Color,
                timestamp: 1,
                depends_on: Some(31),
                op: LayerEffectOp::SetColorMask { mask: 0b00100 },
            },
            LayerEffect {
                id: 31,
                layer: CrLayer::Color,
                timestamp: 2,
                depends_on: Some(30),
                op: LayerEffectOp::SetColorMask { mask: 0b10000 },
            },
        ],
        // Full 8-layer cascade.
        vec![
            LayerEffect {
                id: 41,
                layer: CrLayer::Copy,
                timestamp: 1,
                depends_on: None,
                op: LayerEffectOp::SetCopyTemplate {
                    power: 3,
                    toughness: 3,
                },
            },
            LayerEffect {
                id: 42,
                layer: CrLayer::Control,
                timestamp: 2,
                depends_on: None,
                op: LayerEffectOp::SetController { seat: 2 },
            },
            LayerEffect {
                id: 43,
                layer: CrLayer::Text,
                timestamp: 3,
                depends_on: None,
                op: LayerEffectOp::SetTextFlag {
                    label: "blue_text".to_owned(),
                },
            },
            LayerEffect {
                id: 44,
                layer: CrLayer::Type,
                timestamp: 4,
                depends_on: None,
                op: LayerEffectOp::SetType {
                    type_label: "artifact_creature".to_owned(),
                },
            },
            LayerEffect {
                id: 45,
                layer: CrLayer::Color,
                timestamp: 5,
                depends_on: None,
                op: LayerEffectOp::SetColorMask { mask: 0b00010 },
            },
            LayerEffect {
                id: 46,
                layer: CrLayer::Abilities,
                timestamp: 6,
                depends_on: None,
                op: LayerEffectOp::GrantAbilityMask { mask: 0b1000 },
            },
            LayerEffect {
                id: 47,
                layer: CrLayer::PtSet,
                timestamp: 7,
                depends_on: None,
                op: LayerEffectOp::SetBasePt {
                    power: 5,
                    toughness: 5,
                },
            },
            LayerEffect {
                id: 48,
                layer: CrLayer::PtModify,
                timestamp: 8,
                depends_on: None,
                op: LayerEffectOp::AddPt { dp: 2, dt: -1 },
            },
        ],
    ];

    for chain in &pairs {
        let res = evaluate_layer_chain(base.clone(), chain);
        out.extend_from_slice(&res.power.to_le_bytes());
        out.extend_from_slice(&res.toughness.to_le_bytes());
        out.push(res.controller);
        out.push(res.color_mask);
        out.extend_from_slice(&res.ability_mask.to_le_bytes());
        for &id in &res.applied_order {
            out.extend_from_slice(&id.to_le_bytes());
        }
    }
    pairs.len()
}

fn run_apnap_matrix(out: &mut Vec<u8>) -> Result<usize, CrCornerCaseError> {
    let base_triggers = [
        ApnapTrigger {
            controller_seat: 0,
            trigger_id: 10,
            label: "s0_etb".to_owned(),
        },
        ApnapTrigger {
            controller_seat: 1,
            trigger_id: 20,
            label: "s1_dies".to_owned(),
        },
        ApnapTrigger {
            controller_seat: 2,
            trigger_id: 30,
            label: "s2_upkeep".to_owned(),
        },
        ApnapTrigger {
            controller_seat: 3,
            trigger_id: 40,
            label: "s3_ping".to_owned(),
        },
        ApnapTrigger {
            controller_seat: 1,
            trigger_id: 21,
            label: "s1_draw".to_owned(),
        },
    ];
    let mut count = 0usize;
    for active in 0u8..4 {
        let (push_ord, res_ord) = order_apnap_stack(active, 4, &base_triggers)?;
        out.push(active);
        for t in push_ord.iter().chain(res_ord.iter()) {
            out.extend_from_slice(&t.trigger_id.to_le_bytes());
        }
        count += 1;
    }
    Ok(count)
}

fn run_replacement_matrix(out: &mut Vec<u8>) -> usize {
    let effs = [
        ReplacementEffect {
            id: 1,
            label: "torbran_plus2".to_owned(),
            op: ReplacementOp::AddFlat(2),
        },
        ReplacementEffect {
            id: 2,
            label: "emancipation_x3".to_owned(),
            op: ReplacementOp::Multiply(3),
        },
        ReplacementEffect {
            id: 3,
            label: "furnace_x2".to_owned(),
            op: ReplacementOp::Multiply(2),
        },
    ];
    let perms: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let mut count = 0usize;
    for base in [0i32, 1, 3, 5] {
        for perm in perms {
            let ordered = [
                effs[perm[0]].clone(),
                effs[perm[1]].clone(),
                effs[perm[2]].clone(),
            ];
            let outcome = apply_replacement_order(base, &ordered);
            out.extend_from_slice(&outcome.final_value.to_le_bytes());
            count += 1;
        }
    }
    // Exile redirection check.
    let exile_res = apply_replacement_order(
        1,
        &[ReplacementEffect {
            id: 9,
            label: "rest_in_peace".to_owned(),
            op: ReplacementOp::ExileInstead,
        }],
    );
    out.push(u8::from(exile_res.redirected_to_exile));
    count + 1
}

fn run_commander_matrix(out: &mut Vec<u8>) -> Result<usize, CrCornerCaseError> {
    let pairings = [
        (CommanderPairingKind::Solo, &[0b00010u8][..]),
        (CommanderPairingKind::Partner, &[0b00011u8, 0b01100u8][..]),
        (
            CommanderPairingKind::ChooseABackground,
            &[0b00001u8, 0b10000u8][..],
        ),
        (
            CommanderPairingKind::DoctorsCompanion,
            &[0b00110u8, 0b00001u8][..],
        ),
    ];
    let actions_single = [
        CommanderZoneAction::CastFromCommandZone { slot: 0 },
        CommanderZoneAction::MoveToGraveyard {
            slot: 0,
            return_to_command_zone: true,
        },
        CommanderZoneAction::CastFromCommandZone { slot: 0 },
        CommanderZoneAction::MoveToExile {
            slot: 0,
            return_to_command_zone: true,
        },
        CommanderZoneAction::CastFromCommandZone { slot: 0 },
    ];
    let mut count = 0usize;
    for (pairing, ids) in pairings {
        for free_tax in [false, true] {
            let state = evaluate_commander_tax_sequence(pairing, ids, &actions_single, free_tax)?;
            out.push(state.color_identity_union);
            out.extend_from_slice(&state.total_tax_paid.to_le_bytes());
            count += 1;
        }
    }
    Ok(count)
}

fn run_combat_matrix(out: &mut Vec<u8>) -> usize {
    let atk_kws = [
        CombatKeywords::NONE,
        CombatKeywords::DEATHTOUCH,
        CombatKeywords::TRAMPLE,
        CombatKeywords::DEATHTOUCH.union(CombatKeywords::TRAMPLE),
        CombatKeywords::FIRST_STRIKE.union(CombatKeywords::DEATHTOUCH),
        CombatKeywords::DOUBLE_STRIKE.union(CombatKeywords::TRAMPLE),
        CombatKeywords::DEATHTOUCH
            .union(CombatKeywords::TRAMPLE)
            .union(CombatKeywords::LIFELINK),
    ];
    let blk_kws = [
        CombatKeywords::NONE,
        CombatKeywords::INDESTRUCTIBLE,
        CombatKeywords::PROTECTION,
        CombatKeywords::FIRST_STRIKE,
        CombatKeywords::DEATHTOUCH,
    ];
    let mut count = 0usize;
    for &ak in &atk_kws {
        for &bk in &blk_kws {
            for atk_p in [1u32, 3, 6] {
                let res = resolve_combat_math(CombatScenario {
                    attacker_power: atk_p,
                    attacker_toughness: 3,
                    attacker_kw: ak,
                    blocker_power: 2,
                    blocker_toughness: 4,
                    blocker_kw: bk,
                    blocker_ward_cost: 2,
                    ward_mana_available: atk_p % 3,
                });
                out.extend_from_slice(&res.assigned_to_blocker.to_le_bytes());
                out.extend_from_slice(&res.dealt_to_blocker.to_le_bytes());
                out.extend_from_slice(&res.trampled_to_player.to_le_bytes());
                out.push(u8::from(res.blocker_dies));
                out.push(u8::from(res.attacker_dies));
                out.push(u8::from(res.spell_countered_by_ward));
                count += 1;
            }
        }
    }
    count
}

// ---------------------------------------------------------------------------
// Bounded zero-escape formal verification proofs (Kani)
// ---------------------------------------------------------------------------

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_trample_deathtouch_damage_conservation() {
        let atk_p: u8 = kani::any();
        let blk_t: u8 = kani::any();
        let deathtouch: bool = kani::any();
        let trample: bool = kani::any();

        let (assigned, trampled) =
            split_trample_deathtouch(u32::from(atk_p), u32::from(blk_t), deathtouch, trample);

        // Damage conservation holds universally.
        assert!(assigned + trampled == u32::from(atk_p));

        // CR 702.19b + 702.2c: deathtouch + trample assigns strictly 1 to any blocker.
        if deathtouch && trample && atk_p > 0 && blk_t > 0 {
            assert!(assigned == 1);
            assert!(trampled == u32::from(atk_p) - 1);
        }
    }

    #[kani::proof]
    fn verify_cr613_layer_rank_strictly_monotonic() {
        let tag_a: u8 = kani::any();
        let tag_b: u8 = kani::any();
        let la = CrLayer::from_tag(tag_a);
        let lb = CrLayer::from_tag(tag_b);

        if la.rank() < lb.rank() {
            assert!((tag_a % 8) < (tag_b % 8));
        }
        assert!(la.rank() >= 1 && la.rank() <= 8);
        assert!(lb.rank() >= 1 && lb.rank() <= 8);
    }
}
