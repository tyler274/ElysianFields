//! Wave M clean-room MTG/Commander mechanics kernel (`g167_devotion_dredge_cycling_regen`).
//!
//! Covers 4 CR-cited subsystems while reusing existing `ef-mtg-rules` types:
//! 1. **Devotion, Domain, Affinity-for-Types & Converge/Sunburst**
//!    (CR 700.5, CR 207.2c, CR 702.41, CR 702.44) reusing [`Color`], [`ManaCost`], [`ManaSymbol`].
//! 2. **Dredge, Surveil, Explore, Connive & Manifest Dread**
//!    (CR 702.52, CR 701.42, CR 701.40, CR 701.47, CR 701.62).
//! 3. **Forecast, Transmute, Cycling/Typecycling, Unearth, Encore & Dash**
//!    (CR 702.57/53/29/84/141/109) reusing [`ManaCost`], [`ManaPool`], [`ZoneKind`].
//! 4. **Regenerate, Umbra Armor, Indestructible-vs-Zero-Toughness & Multi-Blocker Damage**
//!    (CR 701.15, CR 702.89, CR 704.5f, CR 510.1c) reusing [`TapState`].

#![forbid(unsafe_code)]

use crate::ids::{ObjectId, PlayerId};
use crate::mana::{Color, ManaCost, ManaPool, ManaSymbol};
use crate::state::TapState;
use crate::zones::ZoneKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use thiserror::Error;

// ============================================================================
// 1. Devotion, Domain, Affinity & Converge/Sunburst
//    (CR 700.5, CR 207.2c, CR 702.41, CR 702.44)
// ============================================================================

/// The five basic land types counted by Domain (CR 305.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BasicLandType {
    Plains,
    Island,
    Swamp,
    Mountain,
    Forest,
}

/// Computes CR 700.5 devotion to `target_colors` across all supplied permanent mana costs.
///
/// Each colored, Phyrexian, or hybrid mana symbol containing at least one color from
/// `target_colors` contributes exactly `1` (dual-color devotion never double-counts a
/// hybrid symbol matching both colors, CR 700.5).
#[must_use]
pub fn devotion_to(permanent_costs: &[ManaCost], target_colors: &[Color]) -> u32 {
    let mut total = 0u32;
    for cost in permanent_costs {
        for symbol in &cost.symbols {
            let matches = match *symbol {
                ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => target_colors.contains(&c),
                ManaSymbol::Hybrid(a, b) => {
                    target_colors.contains(&a) || target_colors.contains(&b)
                }
                ManaSymbol::Generic(_) | ManaSymbol::Colorless | ManaSymbol::VariableX => false,
            };
            if matches {
                total = total.saturating_add(1);
            }
        }
    }
    total
}

/// Computes Domain (`0..=5` distinct basic land types among controlled lands).
#[must_use]
pub fn domain_count(land_types: &[BasicLandType]) -> u32 {
    let unique: BTreeSet<BasicLandType> = land_types.iter().copied().collect();
    u32::try_from(unique.len()).unwrap_or(5)
}

/// Computes Affinity generic mana cost after reduction, floored at `0` (CR 702.41).
#[must_use]
pub const fn affinity_generic_cost(base_generic: u32, matching_permanents: u32) -> u32 {
    base_generic.saturating_sub(matching_permanents)
}

/// Computes Converge / Sunburst count (`0..=5` distinct colors of mana spent, CR 702.44).
#[must_use]
pub fn converge_colors_spent(colors_spent: &[Color]) -> u32 {
    let unique: BTreeSet<Color> = colors_spent.iter().copied().collect();
    u32::try_from(unique.len()).unwrap_or(5)
}

// ============================================================================
// 2. Dredge, Surveil, Explore, Connive & Manifest Dread
//    (CR 702.52, CR 701.42, CR 701.40, CR 701.47, CR 701.62)
// ============================================================================

/// Errors raised during Dredge draw replacement (CR 702.52a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DredgeError {
    /// Library has fewer than `required` cards; Dredge replacement cannot be applied.
    #[error("library has {available} cards, fewer than dredge {required}")]
    InsufficientLibrary { required: u32, available: usize },
}

/// Outcome of applying Dredge draw replacement (CR 702.52a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DredgeOutcome {
    /// Number of cards milled from the library.
    pub milled_count: u32,
    /// Dredge card returned from graveyard to hand.
    pub returned_to_hand: ObjectId,
    /// Destination zone of the Dredge card (`Hand`).
    pub destination: ZoneKind,
}

/// Replaces a card draw with Dredge `dredge_n` if the library has at least `dredge_n` cards.
pub fn apply_dredge_draw_replacement(
    dredge_n: u32,
    library_len: usize,
    dredge_card_id: ObjectId,
) -> Result<DredgeOutcome, DredgeError> {
    if library_len < (dredge_n as usize) {
        return Err(DredgeError::InsufficientLibrary {
            required: dredge_n,
            available: library_len,
        });
    }
    Ok(DredgeOutcome {
        milled_count: dredge_n,
        returned_to_hand: dredge_card_id,
        destination: ZoneKind::Hand,
    })
}

/// Outcome of resolving Surveil (CR 701.42).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurveilOutcome {
    /// Cards placed into the graveyard.
    pub to_graveyard: Vec<ObjectId>,
    /// Remaining cards kept on top of the library (in supplied order).
    pub kept_on_top: Vec<ObjectId>,
}

/// Splits looked-at top cards between graveyard and top of library for Surveil.
#[must_use]
pub fn resolve_surveil(looked_cards: &[ObjectId], chosen_graveyard: &[ObjectId]) -> SurveilOutcome {
    let gy_set: BTreeSet<ObjectId> = chosen_graveyard.iter().copied().collect();
    let mut to_graveyard = Vec::new();
    let mut kept_on_top = Vec::new();
    for &id in looked_cards {
        if gy_set.contains(&id) {
            to_graveyard.push(id);
        } else {
            kept_on_top.push(id);
        }
    }
    SurveilOutcome {
        to_graveyard,
        kept_on_top,
    }
}

/// Outcome of resolving Explore (CR 701.40).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExploreOutcome {
    /// Revealed top card.
    pub revealed_card: ObjectId,
    /// Destination zone for the revealed card (`Hand`, `Library`, or `Graveyard`).
    pub destination: ZoneKind,
    /// `+1/+1` counters added to the exploring creature (`0` for land, `1` for nonland).
    pub plus_one_counters_added: u32,
}

/// Resolves Explore: lands go to hand; nonlands grant a `+1/+1` counter and stay on top
/// or move to graveyard based on `keep_on_top`.
#[must_use]
pub const fn resolve_explore(
    revealed_card: ObjectId,
    is_land: bool,
    keep_on_top: bool,
) -> ExploreOutcome {
    if is_land {
        ExploreOutcome {
            revealed_card,
            destination: ZoneKind::Hand,
            plus_one_counters_added: 0,
        }
    } else {
        ExploreOutcome {
            revealed_card,
            destination: if keep_on_top {
                ZoneKind::Library
            } else {
                ZoneKind::Graveyard
            },
            plus_one_counters_added: 1,
        }
    }
}

/// Outcome of resolving Connive (CR 701.47).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConniveOutcome {
    /// Card drawn.
    pub drawn: ObjectId,
    /// Card discarded.
    pub discarded: ObjectId,
    /// `+1/+1` counters placed on the conniving creature (`1` if discarded card was nonland).
    pub plus_one_counters_added: u32,
}

/// Resolves Connive: draw, discard, and add a `+1/+1` counter iff the discarded card is nonland.
#[must_use]
pub const fn resolve_connive(
    drawn: ObjectId,
    discarded: ObjectId,
    discarded_is_nonland: bool,
) -> ConniveOutcome {
    ConniveOutcome {
        drawn,
        discarded,
        plus_one_counters_added: if discarded_is_nonland { 1 } else { 0 },
    }
}

/// Outcome of resolving Manifest Dread (CR 701.62).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestDreadOutcome {
    /// Card manifested face down as a 2/2 creature on the battlefield.
    pub manifested_card: ObjectId,
    /// Unchosen card put into the owner's graveyard.
    pub graveyard_card: ObjectId,
    /// Face-down manifested creature stats `(2, 2)`.
    pub face_down_pt: (i32, i32),
}

/// Resolves Manifest Dread across the top two library cards.
#[must_use]
pub const fn resolve_manifest_dread(
    top_two: [ObjectId; 2],
    pick_first: bool,
) -> ManifestDreadOutcome {
    let (manifested_card, graveyard_card) = if pick_first {
        (top_two[0], top_two[1])
    } else {
        (top_two[1], top_two[0])
    };
    ManifestDreadOutcome {
        manifested_card,
        graveyard_card,
        face_down_pt: (2, 2),
    }
}

// ============================================================================
// 3. Forecast, Transmute, Cycling/Typecycling, Unearth, Encore & Dash
//    (CR 702.57, 702.53, 702.29, 702.84, 702.141, 702.109)
// ============================================================================

/// Errors raised by Cycling / Typecycling / Transmute / Dash activations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AlternateHandError {
    /// Mana pool cannot pay the activation/cast cost.
    #[error("insufficient mana to pay cost of mana value {required_mv}")]
    InsufficientMana { required_mv: u32 },
    /// Transmute requires sorcery-speed timing (CR 702.53a).
    #[error("transmute may only be activated as a sorcery")]
    TransmuteRequiresSorcerySpeed,
    /// Transmuted library card mana value does not match source card mana value.
    #[error(
        "transmute target mana value {found_mv} does not match source mana value {expected_mv}"
    )]
    TransmuteManaValueMismatch { expected_mv: u32, found_mv: u32 },
    /// Forecast may only be activated during controller's upkeep (CR 702.57a).
    #[error("forecast may only be activated during your upkeep")]
    ForecastRequiresUpkeep,
    /// Forecast may only be activated once per turn per card.
    #[error("forecast on card {card_id} was already activated this turn")]
    ForecastAlreadyUsedThisTurn { card_id: ObjectId },
}

/// Outcome of activating Cycling or Typecycling (CR 702.29).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CyclingOutcome {
    /// Card discarded to pay Cycling.
    pub discarded_card: ObjectId,
    /// Optional typecycling subtype filter (`None` for plain draw-a-card cycling).
    pub typecycle_filter: Option<String>,
    /// Whether the activation draws a card (`true` for plain cycling).
    pub draws_card: bool,
}

/// Atomically pays Cycling or Typecycling cost and emits the result.
pub fn activate_cycling(
    card_id: ObjectId,
    cost: &ManaCost,
    typecycle_filter: Option<&str>,
    pool: &mut ManaPool,
) -> Result<CyclingOutcome, AlternateHandError> {
    let mut working = *pool;
    if working.spend_cost(cost).is_err() {
        return Err(AlternateHandError::InsufficientMana {
            required_mv: cost.mana_value(),
        });
    }
    *pool = working;
    Ok(CyclingOutcome {
        discarded_card: card_id,
        typecycle_filter: typecycle_filter.map(str::to_owned),
        draws_card: typecycle_filter.is_none(),
    })
}

/// Tracks once-per-turn Forecast activations during upkeep (CR 702.57a).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ForecastTracker {
    /// Turn number of the most recent reset.
    pub current_turn: u32,
    /// Cards whose Forecast ability has already been activated this turn.
    pub used_this_turn: BTreeSet<ObjectId>,
}

impl ForecastTracker {
    /// Creates a fresh Forecast tracker.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            current_turn: 1,
            used_this_turn: BTreeSet::new(),
        }
    }

    /// Resets per-turn usage at the start of a new turn.
    pub fn begin_turn(&mut self, turn: u32) {
        self.current_turn = turn;
        self.used_this_turn.clear();
    }

    /// Attempts to activate Forecast on `card_id` during the controller's upkeep.
    pub fn activate(
        &mut self,
        card_id: ObjectId,
        is_controller_upkeep: bool,
    ) -> Result<(), AlternateHandError> {
        if !is_controller_upkeep {
            return Err(AlternateHandError::ForecastRequiresUpkeep);
        }
        if self.used_this_turn.contains(&card_id) {
            return Err(AlternateHandError::ForecastAlreadyUsedThisTurn { card_id });
        }
        let _ = self.used_this_turn.insert(card_id);
        Ok(())
    }
}

/// Outcome of activating Transmute (CR 702.53a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransmuteOutcome {
    /// Card discarded to pay Transmute.
    pub discarded_card: ObjectId,
    /// Tutored card sharing the exact mana value.
    pub found_card: ObjectId,
    /// Shared mana value.
    pub mana_value: u32,
}

/// Validates sorcery speed, mana cost, and exact mana value equality for Transmute.
pub fn activate_transmute(
    discarded_card: ObjectId,
    source_mv: u32,
    found_card: ObjectId,
    found_mv: u32,
    cost: &ManaCost,
    is_sorcery_speed: bool,
    pool: &mut ManaPool,
) -> Result<TransmuteOutcome, AlternateHandError> {
    if !is_sorcery_speed {
        return Err(AlternateHandError::TransmuteRequiresSorcerySpeed);
    }
    if found_mv != source_mv {
        return Err(AlternateHandError::TransmuteManaValueMismatch {
            expected_mv: source_mv,
            found_mv,
        });
    }
    let mut working = *pool;
    if working.spend_cost(cost).is_err() {
        return Err(AlternateHandError::InsufficientMana {
            required_mv: cost.mana_value(),
        });
    }
    *pool = working;
    Ok(TransmuteOutcome {
        discarded_card,
        found_card,
        mana_value: source_mv,
    })
}

/// Graveyard haste-and-exile mechanic kind (Unearth or Encore).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraveyardBlitzKind {
    /// Unearth (CR 702.84).
    Unearth,
    /// Encore (CR 702.141).
    Encore,
}

/// Tracks a creature/token brought onto the battlefield via Unearth or Encore.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraveyardBlitzState {
    /// Object ID returned from graveyard (or Encore token).
    pub object_id: ObjectId,
    /// Unearth or Encore.
    pub kind: GraveyardBlitzKind,
    /// Grants haste on entry.
    pub has_haste: bool,
    /// Owner player ID.
    pub owner: PlayerId,
}

impl GraveyardBlitzState {
    /// Creates an active Unearth or Encore permanent with haste.
    #[must_use]
    pub const fn new(object_id: ObjectId, kind: GraveyardBlitzKind, owner: PlayerId) -> Self {
        Self {
            object_id,
            kind,
            has_haste: true,
            owner,
        }
    }

    /// Replaces any leave-battlefield destination other than Exile with `ZoneKind::Exile`
    /// for Unearth (CR 702.84a). Encore tokens have no LTB exile replacement (CR 702.141a).
    #[must_use]
    pub const fn leave_battlefield_destination(self, requested: ZoneKind) -> ZoneKind {
        match self.kind {
            GraveyardBlitzKind::Unearth => ZoneKind::Exile,
            GraveyardBlitzKind::Encore => requested,
        }
    }

    /// End-step cleanup destination: Exile for Unearth (CR 702.84a), Graveyard (sacrifice)
    /// for Encore (CR 702.141a, before CR 704.5d ceases the token).
    #[must_use]
    pub const fn end_step_destination(self) -> ZoneKind {
        match self.kind {
            GraveyardBlitzKind::Unearth => ZoneKind::Exile,
            GraveyardBlitzKind::Encore => ZoneKind::Graveyard,
        }
    }
}

/// Outcome of casting a creature via Dash (CR 702.109).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DashOutcome {
    /// Mana value of the paid Dash cost.
    pub paid_mana_value: u32,
    /// Dashed creature enters with haste.
    pub has_haste: bool,
    /// Scheduled return-to-hand destination at end step.
    pub end_step_destination: ZoneKind,
}

/// Atomically pays a creature's Dash alternate cost (CR 702.109a).
pub fn activate_dash(
    dash_cost: &ManaCost,
    pool: &mut ManaPool,
) -> Result<DashOutcome, AlternateHandError> {
    let mut working = *pool;
    if working.spend_cost(dash_cost).is_err() {
        return Err(AlternateHandError::InsufficientMana {
            required_mv: dash_cost.mana_value(),
        });
    }
    *pool = working;
    Ok(DashOutcome {
        paid_mana_value: dash_cost.mana_value(),
        has_haste: true,
        end_step_destination: ZoneKind::Hand,
    })
}

// ============================================================================
// 4. Regenerate, Umbra Armor, Indestructible-vs-Zero-Toughness & Multi-Blocker
//    (CR 701.15, CR 702.89, CR 704.5f, CR 510.1c)
// ============================================================================

/// Reason a permanent would be destroyed or moved to graveyard by SBAs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DestructionCause {
    /// Spell/ability destroy effect.
    DestroyEffect,
    /// Lethal combat or noncombat damage (CR 704.5g).
    LethalDamage,
    /// Zero or negative toughness SBA (CR 704.5f).
    ZeroOrLessToughness,
    /// Sacrifice effect (cannot be prevented/regenerated/Indestructible).
    Sacrifice,
}

/// Permanent durability state covering Regeneration, Umbra Armor, and Indestructible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DurabilityState {
    /// Current tap state reusing [`TapState`].
    pub tap_state: TapState,
    /// Whether the permanent is currently attacking or blocking.
    pub in_combat: bool,
    /// Marked damage currently on the permanent.
    pub marked_damage: u32,
    /// Whether the permanent has Indestructible.
    pub indestructible: bool,
    /// Active regeneration shields (CR 701.15).
    pub regen_shields: u32,
    /// Attached Umbra Armor Auras (CR 702.89).
    pub umbra_armors: u32,
}

/// Outcome of evaluating destruction / lethal damage / zero-toughness against [`DurabilityState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurvivalOutcome {
    /// Survived without using shields (Indestructible ignored destroy/lethal damage).
    SurvivedIndestructible,
    /// Saved by consuming 1 regeneration shield (tapped, removed from combat, damage cleared).
    Regenerated,
    /// Saved by sacrificing 1 Umbra Armor Aura (damage cleared).
    SavedByUmbraArmor,
    /// Moved to graveyard (sacrifice or zero-or-less toughness ignores shields/Indestructible).
    PutIntoGraveyard,
}

/// Evaluates whether a permanent survives `cause` given its [`DurabilityState`].
pub fn evaluate_durability(
    state: &mut DurabilityState,
    cause: DestructionCause,
) -> SurvivalOutcome {
    match cause {
        DestructionCause::Sacrifice | DestructionCause::ZeroOrLessToughness => {
            SurvivalOutcome::PutIntoGraveyard
        }
        DestructionCause::DestroyEffect | DestructionCause::LethalDamage => {
            if state.indestructible {
                return SurvivalOutcome::SurvivedIndestructible;
            }
            if state.regen_shields > 0 {
                state.regen_shields -= 1;
                state.tap_state = TapState::Tapped;
                state.in_combat = false;
                state.marked_damage = 0;
                return SurvivalOutcome::Regenerated;
            }
            if state.umbra_armors > 0 {
                state.umbra_armors -= 1;
                state.marked_damage = 0;
                return SurvivalOutcome::SavedByUmbraArmor;
            }
            SurvivalOutcome::PutIntoGraveyard
        }
    }
}

/// Blocker entry in the attacker's declared CR 510.1c damage assignment order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockerDamageSlot {
    /// Blocker object ID.
    pub blocker_id: ObjectId,
    /// Minimum damage considered lethal (1 if attacker has Deathtouch, else remaining toughness).
    pub lethal_needed: u32,
}

/// Errors raised when validating multi-blocker lethal damage assignment order (CR 510.1c).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DamageAssignmentError {
    /// Total assigned damage (including trample) does not match attacker's power.
    #[error("assigned total {assigned} does not equal attacker power {expected}")]
    TotalMismatch { expected: u32, assigned: u32 },
    /// Blocker `index` did not receive lethal damage before damage moved to a later blocker.
    #[error(
        "blocker {blocker_id} must receive lethal {needed} before later assignment (got {assigned})"
    )]
    OrderViolation {
        blocker_id: ObjectId,
        needed: u32,
        assigned: u32,
    },
    /// Excess damage assigned to defending player without Trample.
    #[error("cannot assign {excess} damage to defending player without trample")]
    TrampleRequired { excess: u32 },
}

/// Validates CR 510.1c multi-blocker lethal damage assignment ordering and Trample excess.
pub fn validate_multiblocker_damage_assignment(
    attacker_power: u32,
    has_trample: bool,
    ordered_blockers: &[BlockerDamageSlot],
    assigned_per_blocker: &[u32],
    player_trample_damage: u32,
) -> Result<(), DamageAssignmentError> {
    if !has_trample && player_trample_damage > 0 {
        return Err(DamageAssignmentError::TrampleRequired {
            excess: player_trample_damage,
        });
    }
    let blocker_sum: u32 = assigned_per_blocker
        .iter()
        .copied()
        .fold(0u32, u32::saturating_add);
    let total = blocker_sum.saturating_add(player_trample_damage);
    if total != attacker_power {
        return Err(DamageAssignmentError::TotalMismatch {
            expected: attacker_power,
            assigned: total,
        });
    }
    for (idx, slot) in ordered_blockers.iter().enumerate() {
        let got = assigned_per_blocker.get(idx).copied().unwrap_or(0);
        let has_later_damage =
            assigned_per_blocker.iter().skip(idx + 1).any(|&d| d > 0) || player_trample_damage > 0;
        if has_later_damage && got < slot.lethal_needed {
            return Err(DamageAssignmentError::OrderViolation {
                blocker_id: slot.blocker_id,
                needed: slot.lethal_needed,
                assigned: got,
            });
        }
    }
    Ok(())
}
