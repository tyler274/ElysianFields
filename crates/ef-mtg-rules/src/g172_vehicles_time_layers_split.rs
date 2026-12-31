//! Wave Q clean-room MTG/Commander mechanics kernel (`g172_vehicles_time_layers_split`).
//!
//! Covers 4 CR-cited mechanic pillars while reusing existing `ef-mtg-rules` types:
//! 1. **Vehicles / Crew / Saddle / Mount / Station** (CR 702.122, 702.171) reusing
//!    [`VehicleState`], [`MountState`], [`CrewCandidate`], and [`CrewError`].
//! 2. **Time Counters / Vanishing / Fading / Echo / Cumulative Upkeep**
//!    (CR 702.63, 702.32, 702.30, 702.24).
//! 3. **Layer 4/5 Type- & Color-Changing Continuous Effects** (Blood Moon, Urborg, Dryad,
//!    Painter's Servant, dependency ordering CR 613.1d-e, 613.8) reusing [`BaseCharacteristics`],
//!    [`ContinuousEffect`], [`EffectModification`], [`Layer`], [`LayerDependencyEdge`], and
//!    [`evaluate_layers_with_dependencies`].
//! 4. **Split Cards / Fuse / Aftermath / Rooms / Omen & Modal Spells / Escalate**
//!    (CR 709, 702.102, 702.127, 700.2) reusing [`RoomState`], [`SplitCardKind`],
//!    [`SplitCastChoice`], [`cast_split_card`], and [`split_mana_value_off_stack`].

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::g158_morph_mutate_classes_split::{
    RoomState, SplitCardKind, SplitCastChoice, SplitCastError, SplitCastOutcome, cast_split_card,
    split_mana_value_off_stack,
};
use crate::g161_planeswalkers_triggers_mana_crew::{
    CrewCandidate, CrewError, MountState, VehicleState,
};
use crate::ids::ObjectId;
use crate::layers::{
    BaseCharacteristics, ContinuousEffect, EffectModification, EffectiveCharacteristics, Layer,
    LayerDependencyEdge, LayerOrderPlan, evaluate_layers_with_dependencies,
};
use crate::mana::Color;
use crate::zones::ZoneKind;

// ============================================================================
// 1. Vehicles / Crew / Saddle / Mount / Station (CR 702.122, 702.171)
// ============================================================================

/// Errors emitted when activating Station.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum StationError {
    /// Station may only be activated as a sorcery by the active player.
    #[error("station may only be activated by the active player at sorcery speed")]
    NotSorcerySpeed,
    /// Station cannot tap itself to add charge counters.
    #[error("station permanent {object_id} cannot tap itself")]
    SelfTap {
        /// Station permanent object ID.
        object_id: ObjectId,
    },
    /// Candidate is not a creature.
    #[error("station candidate {object_id} is not a creature")]
    NotCreature {
        /// Candidate object ID.
        object_id: ObjectId,
    },
    /// Candidate is already tapped.
    #[error("station candidate {object_id} is already tapped")]
    AlreadyTapped {
        /// Candidate object ID.
        object_id: ObjectId,
    },
}

/// Runtime state for a Station permanent accumulating charge counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationState {
    /// Permanent object ID.
    pub object_id: ObjectId,
    /// Charge counter threshold required to activate full Station status.
    pub threshold: u32,
    /// Current charge counters on the permanent.
    pub charge_counters: u32,
}

impl StationState {
    /// Creates a new Station permanent starting at zero charge counters.
    #[must_use]
    pub const fn new(object_id: ObjectId, threshold: u32) -> Self {
        Self {
            object_id,
            threshold,
            charge_counters: 0,
        }
    }

    /// Returns `true` when charge counters meet or exceed `threshold`.
    #[must_use]
    pub const fn is_online(self) -> bool {
        self.charge_counters >= self.threshold
    }

    /// Taps another untapped creature at sorcery speed, adding `max(power, 0)` charge counters.
    pub fn activate_station(
        &mut self,
        candidate: CrewCandidate,
        is_active_player: bool,
        sorcery_speed: bool,
    ) -> Result<u32, StationError> {
        if !is_active_player || !sorcery_speed {
            return Err(StationError::NotSorcerySpeed);
        }
        if candidate.object_id == self.object_id {
            return Err(StationError::SelfTap {
                object_id: self.object_id,
            });
        }
        if !candidate.is_creature {
            return Err(StationError::NotCreature {
                object_id: candidate.object_id,
            });
        }
        if candidate.tapped {
            return Err(StationError::AlreadyTapped {
                object_id: candidate.object_id,
            });
        }
        let added = u32::try_from(candidate.power.max(0)).unwrap_or(u32::MAX);
        self.charge_counters = self.charge_counters.saturating_add(added);
        Ok(self.charge_counters)
    }
}

/// Helper re-exposing [`VehicleState`] Crew execution.
pub fn crew_vehicle(
    vehicle: &mut VehicleState,
    candidates: &[CrewCandidate],
) -> Result<Vec<ObjectId>, CrewError> {
    vehicle.crew(candidates)
}

/// Helper re-exposing [`MountState`] Saddle execution.
pub fn saddle_mount(
    mount: &mut MountState,
    candidates: &[CrewCandidate],
    is_active_player: bool,
    sorcery_speed: bool,
) -> Result<Vec<ObjectId>, CrewError> {
    mount.saddle(candidates, is_active_player, sorcery_speed)
}

// ============================================================================
// 2. Time Counters / Vanishing / Fading / Echo / Cumulative Upkeep
//    (CR 702.63, 702.32, 702.30, 702.24)
// ============================================================================

/// Outcome of an upkeep trigger for Vanishing, Fading, Echo, or Cumulative Upkeep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpkeepSurvival {
    /// Permanent remained on the battlefield.
    Stayed,
    /// Permanent was sacrificed.
    Sacrificed,
}

/// Runtime state for Vanishing N (CR 702.63).
///
/// Removes one time counter during upkeep; sacrifices when the **last** time counter is removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VanishingState {
    /// Remaining time counters.
    pub time_counters: u32,
    /// Whether the permanent is still on the battlefield.
    pub on_battlefield: bool,
}

impl VanishingState {
    /// Creates a permanent entering with `initial` time counters.
    #[must_use]
    pub const fn new(initial: u32) -> Self {
        Self {
            time_counters: initial,
            on_battlefield: true,
        }
    }

    /// Processes the controller's upkeep step (CR 702.63a).
    pub const fn tick_upkeep(&mut self) -> UpkeepSurvival {
        if !self.on_battlefield || self.time_counters == 0 {
            return UpkeepSurvival::Stayed;
        }
        self.time_counters -= 1;
        if self.time_counters == 0 {
            self.on_battlefield = false;
            UpkeepSurvival::Sacrificed
        } else {
            UpkeepSurvival::Stayed
        }
    }
}

/// Runtime state for Fading N (CR 702.32).
///
/// Attempts to remove one fade counter during upkeep; sacrifices **when unable** to remove one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FadingState {
    /// Remaining fade counters.
    pub fade_counters: u32,
    /// Whether the permanent is still on the battlefield.
    pub on_battlefield: bool,
}

impl FadingState {
    /// Creates a permanent entering with `initial` fade counters.
    #[must_use]
    pub const fn new(initial: u32) -> Self {
        Self {
            fade_counters: initial,
            on_battlefield: true,
        }
    }

    /// Processes the controller's upkeep step (CR 702.32a).
    pub const fn tick_upkeep(&mut self) -> UpkeepSurvival {
        if !self.on_battlefield {
            return UpkeepSurvival::Sacrificed;
        }
        if self.fade_counters > 0 {
            self.fade_counters -= 1;
            UpkeepSurvival::Stayed
        } else {
            self.on_battlefield = false;
            UpkeepSurvival::Sacrificed
        }
    }
}

/// Runtime state for Echo (CR 702.30).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EchoState {
    /// Whether Echo payment is still owed on the controller's next upkeep.
    pub echo_pending: bool,
    /// Whether the permanent is still on the battlefield.
    pub on_battlefield: bool,
}

impl EchoState {
    /// Creates a newly entered permanent with Echo pending.
    #[must_use]
    pub const fn entered() -> Self {
        Self {
            echo_pending: true,
            on_battlefield: true,
        }
    }

    /// Resolves the upkeep Echo trigger (no-op if Echo was already paid).
    pub const fn resolve_upkeep(&mut self, paid: bool) -> UpkeepSurvival {
        if !self.on_battlefield {
            return UpkeepSurvival::Sacrificed;
        }
        if !self.echo_pending {
            return UpkeepSurvival::Stayed;
        }
        self.echo_pending = false;
        if paid {
            UpkeepSurvival::Stayed
        } else {
            self.on_battlefield = false;
            UpkeepSurvival::Sacrificed
        }
    }
}

/// Runtime state for Cumulative Upkeep (CR 702.24).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CumulativeUpkeepState {
    /// Age counters currently on the permanent.
    pub age_counters: u32,
    /// Generic mana cost required per age counter.
    pub per_age_generic_cost: u32,
    /// Whether the permanent is still on the battlefield.
    pub on_battlefield: bool,
}

impl CumulativeUpkeepState {
    /// Creates a permanent with Cumulative Upkeep `{per_age_generic_cost}`.
    #[must_use]
    pub const fn new(per_age_generic_cost: u32) -> Self {
        Self {
            age_counters: 0,
            per_age_generic_cost,
            on_battlefield: true,
        }
    }

    /// Adds an age counter and resolves paying or declining the total cumulative cost.
    pub const fn resolve_upkeep(
        &mut self,
        available_mana: u32,
        pay: bool,
    ) -> (u32, UpkeepSurvival) {
        if !self.on_battlefield {
            return (0, UpkeepSurvival::Sacrificed);
        }
        self.age_counters = self.age_counters.saturating_add(1);
        let due = self.age_counters.saturating_mul(self.per_age_generic_cost);
        if pay && available_mana >= due {
            (due, UpkeepSurvival::Stayed)
        } else {
            self.on_battlefield = false;
            (due, UpkeepSurvival::Sacrificed)
        }
    }
}

// ============================================================================
// 3. Layer 4/5 Type- & Color-Changing Continuous Effects (CR 613.1d-e, 613.8)
// ============================================================================

/// Builds a Blood Moon-style Layer 4 effect replacing a nonbasic land's types with `Land`, `Mountain`.
#[must_use]
pub fn blood_moon_effect(
    id: u64,
    source: ObjectId,
    target: ObjectId,
    timestamp: u64,
) -> ContinuousEffect {
    ContinuousEffect {
        id,
        source,
        timestamp,
        layer: Layer::Type,
        target,
        effect: EffectModification::SetTypes(vec!["Land".to_owned(), "Mountain".to_owned()]),
    }
}

/// Builds an Urborg-style Layer 4 effect adding the `Swamp` land subtype.
#[must_use]
pub fn urborg_swamp_effect(
    id: u64,
    source: ObjectId,
    target: ObjectId,
    timestamp: u64,
) -> ContinuousEffect {
    ContinuousEffect {
        id,
        source,
        timestamp,
        layer: Layer::Type,
        target,
        effect: EffectModification::AddType("Swamp".to_owned()),
    }
}

/// Builds a Dryad-style Layer 4 effect adding all five basic land subtypes.
#[must_use]
pub fn dryad_all_basic_types_effects(
    start_id: u64,
    source: ObjectId,
    target: ObjectId,
    timestamp: u64,
) -> Vec<ContinuousEffect> {
    ["Plains", "Island", "Swamp", "Mountain", "Forest"]
        .into_iter()
        .enumerate()
        .map(|(i, sub)| ContinuousEffect {
            id: start_id + i as u64,
            source,
            timestamp,
            layer: Layer::Type,
            target,
            effect: EffectModification::AddType(sub.to_owned()),
        })
        .collect()
}

/// Builds a Painter's Servant-style Layer 5 effect adding `color` in addition to other colors.
#[must_use]
pub fn painters_servant_effect(
    id: u64,
    source: ObjectId,
    target: ObjectId,
    timestamp: u64,
    color: Color,
) -> ContinuousEffect {
    ContinuousEffect {
        id,
        source,
        timestamp,
        layer: Layer::Color,
        target,
        effect: EffectModification::AddColor(color),
    }
}

/// Evaluates Layer 4/5 effects with CR 613.8 dependency ordering.
#[must_use]
pub fn evaluate_layer4_layer5(
    base: &BaseCharacteristics,
    effects: &[ContinuousEffect],
    explicit_edges: &[LayerDependencyEdge],
) -> (EffectiveCharacteristics, LayerOrderPlan) {
    evaluate_layers_with_dependencies(base, effects, explicit_edges, false)
}

// ============================================================================
// 4. Split / Fuse / Aftermath / Rooms / Omen & Modal / Escalate (CR 709, 700.2)
// ============================================================================

/// Specification for a modal spell supporting optional repeats and Escalate cost (CR 700.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalSpellSpec {
    /// Total number of printed modes (`0..total_modes`).
    pub total_modes: usize,
    /// Minimum modes required.
    pub min_choices: usize,
    /// Maximum modes permitted.
    pub max_choices: usize,
    /// Whether the same mode index may be selected multiple times.
    pub allow_repeats: bool,
    /// Extra generic mana per additional mode beyond the first (Escalate pattern).
    pub escalate_extra_per_mode: u32,
}

/// Errors produced by modal spell selection and target validation (CR 700.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ModalCastError {
    /// Number of chosen modes is outside `min_choices..=max_choices`.
    #[error("chosen mode count {chosen} outside allowed range {min}..={max}")]
    InvalidModeCount {
        /// Min allowed modes.
        min: usize,
        /// Max allowed modes.
        max: usize,
        /// Actual chosen count.
        chosen: usize,
    },
    /// Mode index is out of bounds.
    #[error("mode index {index} out of bounds for {total_modes} modes")]
    ModeOutOfBounds {
        /// Invalid index.
        index: usize,
        /// Total modes on spell.
        total_modes: usize,
    },
    /// Duplicate mode chosen when repeats are disallowed.
    #[error("duplicate mode index {index} is not allowed")]
    DuplicateModeNotAllowed {
        /// Duplicated mode index.
        index: usize,
    },
    /// Chosen mode lacked a legal target on cast (CR 601.2c / CR 700.2d).
    #[error("chosen mode index {index} has no legal target")]
    IllegalModeTarget {
        /// Mode index missing a legal target.
        index: usize,
    },
}

/// Outcome of validating a modal spell cast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalCastOutcome {
    /// Validated mode indices in chosen order.
    pub chosen_modes: Vec<usize>,
    /// Escalate extra generic mana cost due.
    pub escalate_generic_due: u32,
}

/// Validates modal selection, repeat rules, per-mode target legality, and Escalate extra cost.
pub fn validate_modal_cast(
    spec: ModalSpellSpec,
    chosen_modes: &[usize],
    mode_has_legal_target: &[bool],
) -> Result<ModalCastOutcome, ModalCastError> {
    if chosen_modes.len() < spec.min_choices || chosen_modes.len() > spec.max_choices {
        return Err(ModalCastError::InvalidModeCount {
            min: spec.min_choices,
            max: spec.max_choices,
            chosen: chosen_modes.len(),
        });
    }
    let mut seen = BTreeSet::new();
    for &idx in chosen_modes {
        if idx >= spec.total_modes {
            return Err(ModalCastError::ModeOutOfBounds {
                index: idx,
                total_modes: spec.total_modes,
            });
        }
        if !spec.allow_repeats && !seen.insert(idx) {
            return Err(ModalCastError::DuplicateModeNotAllowed { index: idx });
        }
        if !mode_has_legal_target.get(idx).copied().unwrap_or(false) {
            return Err(ModalCastError::IllegalModeTarget { index: idx });
        }
    }
    let extra_modes = chosen_modes.len().saturating_sub(1);
    let escalate_generic_due = u32::try_from(extra_modes)
        .unwrap_or(u32::MAX)
        .saturating_mul(spec.escalate_extra_per_mode);
    Ok(ModalCastOutcome {
        chosen_modes: chosen_modes.to_vec(),
        escalate_generic_due,
    })
}

/// Choice when casting an Omen split/creature card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OmenCastChoice {
    /// Cast the permanent creature side.
    Creature,
    /// Cast the Omen instant/sorcery side (shuffles into owner's library on resolution).
    Omen,
}

/// Outcome of casting an Omen card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OmenCastOutcome {
    /// Mana value of the chosen side while on the stack.
    pub stack_mana_value: u32,
    /// Destination zone after resolution (`Battlefield` for Creature, `Library` for Omen).
    pub zone_after_resolution: ZoneKind,
    /// Whether owner's library must be shuffled after resolution.
    pub shuffles_library: bool,
}

/// Resolves casting an Omen card (`creature_mv`, `omen_mv`).
#[must_use]
pub const fn resolve_omen_cast(
    creature_mv: u32,
    omen_mv: u32,
    choice: OmenCastChoice,
) -> OmenCastOutcome {
    match choice {
        OmenCastChoice::Creature => OmenCastOutcome {
            stack_mana_value: creature_mv,
            zone_after_resolution: ZoneKind::Battlefield,
            shuffles_library: false,
        },
        OmenCastChoice::Omen => OmenCastOutcome {
            stack_mana_value: omen_mv,
            zone_after_resolution: ZoneKind::Library,
            shuffles_library: true,
        },
    }
}

/// Re-export helper casting split/fuse/aftermath/room cards via [`cast_split_card`].
pub fn cast_wave_q_split(
    kind: &SplitCardKind,
    source_zone: ZoneKind,
    choice: SplitCastChoice,
) -> Result<SplitCastOutcome, SplitCastError> {
    cast_split_card(kind, source_zone, choice)
}

/// Re-export helper returning off-stack mana value via [`split_mana_value_off_stack`].
#[must_use]
pub const fn wave_q_split_off_stack_mv(kind: &SplitCardKind) -> u32 {
    split_mana_value_off_stack(kind)
}

/// Re-export helper reporting battlefield mana value for a [`RoomState`].
#[must_use]
pub const fn wave_q_room_battlefield_mv(room: &RoomState) -> u32 {
    room.battlefield_mana_value()
}
