//! Wave G160.2 clean-room rules parity module covering:
//! - Suspect, Impending, Plot, and Foretell (CR 701.58 / CR 702.176 / CR 702.170 / CR 702.143).
//! - Transforming / Modal double-faced cards and Meld (CR 712 / CR 701.28), reusing
//!   [`crate::dfc`].
//! - Predefined artifact and enchantment tokens (Food, Clue, Treasure, Blood, Map, and
//!   CR 303.4n Role aura uniqueness; CR 111.10).
//! - Attack restrictions/tax and blocking evasion legality (CR 508.1c-d / CR 509.1b-c).

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{ObjectId, PlayerId};
use crate::mana::{Color, ColorIdentity};
use crate::zones::ZoneKind;

// Re-export existing transforming DFC primitives for Wave H callers.
pub use crate::dfc::{DfcFace, DfcFaceSpec, DfcState, TransformOutcome};

// ---------------------------------------------------------------------------
// 1. Suspect, Impending, Plot & Foretell (CR 701.58 / 702.176 / 702.170 / 702.143)
// ---------------------------------------------------------------------------

/// Runtime designation for a Suspected creature (CR 701.58).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SuspectState {
    /// Whether the creature is currently suspected.
    pub suspected: bool,
}

impl SuspectState {
    /// Marks the creature as suspected.
    pub const fn suspect(&mut self) {
        self.suspected = true;
    }

    /// Removes the suspected designation.
    pub const fn clear(&mut self) {
        self.suspected = false;
    }

    /// Suspected creatures gain Menace (CR 701.58b).
    #[must_use]
    pub const fn grants_menace(self) -> bool {
        self.suspected
    }

    /// Suspected creatures cannot block (CR 701.58b).
    #[must_use]
    pub const fn can_block(self) -> bool {
        !self.suspected
    }
}

/// Runtime state for an Impending permanent (CR 702.176).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpendingState {
    /// Remaining time counters placed by Impending.
    pub time_counters: u32,
}

impl ImpendingState {
    /// Creates an Impending permanent entering with `time_counters` time counters.
    #[must_use]
    pub const fn new(time_counters: u32) -> Self {
        Self { time_counters }
    }

    /// Returns `true` only once all time counters have been removed (CR 702.176a).
    #[must_use]
    pub const fn is_creature(self) -> bool {
        self.time_counters == 0
    }

    /// Removes one time counter at the beginning of the controller's end step.
    /// Returns `true` on the exact transition that restores creature status (`1 -> 0`).
    pub const fn tick_end_step(&mut self) -> bool {
        if self.time_counters == 0 {
            return false;
        }
        self.time_counters -= 1;
        self.time_counters == 0
    }
}

/// Exile-for-later-turn keyword category (Plot vs Foretell).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExiledPlanKind {
    /// Plot (CR 702.170): exiled face up, cast free at sorcery speed on a later turn.
    Plot,
    /// Foretell (CR 702.143): exiled face down, cast for foretell cost on a later turn.
    Foretell,
}

/// Card exiled via Plot or Foretell awaiting a later-turn cast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExiledPlanCard {
    /// Exiled object ID.
    pub object_id: ObjectId,
    /// Player who plotted or foretold the card.
    pub owner: PlayerId,
    /// Turn number when the card was exiled.
    pub exiled_on_turn: u32,
    /// Plot or Foretell rule kind.
    pub kind: ExiledPlanKind,
    /// `true` for Foretell (face down), `false` for Plot (face up).
    pub is_face_down: bool,
    /// Generic mana cost payable on a later turn (`0` for Plot).
    pub later_generic_cost: u32,
    /// Whether the exiled card has already been cast.
    pub consumed: bool,
}

/// Errors returned when attempting to cast a plotted or foretold card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ExiledPlanError {
    /// Only the owner may cast their plotted or foretold card.
    #[error("actor {actor} does not own planned card owned by {owner}")]
    NotOwner { actor: PlayerId, owner: PlayerId },
    /// Card was already cast.
    #[error("planned card {object_id} has already been cast")]
    AlreadyCast { object_id: ObjectId },
    /// Cannot cast on the same turn the card was plotted or foretold.
    #[error("cannot cast planned card on turn {current_turn} (exiled on turn {exiled_on_turn})")]
    SameTurnForbidden {
        current_turn: u32,
        exiled_on_turn: u32,
    },
    /// Plot requires sorcery-speed timing (CR 702.170d).
    #[error("plotted card {object_id} may only be cast as a sorcery")]
    PlotRequiresSorcerySpeed { object_id: ObjectId },
}

impl ExiledPlanCard {
    /// Plots a card face up to cast free on a later turn (CR 702.170).
    #[must_use]
    pub const fn plot(object_id: ObjectId, owner: PlayerId, exiled_on_turn: u32) -> Self {
        Self {
            object_id,
            owner,
            exiled_on_turn,
            kind: ExiledPlanKind::Plot,
            is_face_down: false,
            later_generic_cost: 0,
            consumed: false,
        }
    }

    /// Foretells a card face down for `foretell_generic_cost` on a later turn (CR 702.143).
    #[must_use]
    pub const fn foretell(
        object_id: ObjectId,
        owner: PlayerId,
        exiled_on_turn: u32,
        foretell_generic_cost: u32,
    ) -> Self {
        Self {
            object_id,
            owner,
            exiled_on_turn,
            kind: ExiledPlanKind::Foretell,
            is_face_down: true,
            later_generic_cost: foretell_generic_cost,
            consumed: false,
        }
    }

    /// Validates and consumes casting this plotted/foretold card on `current_turn`.
    /// Returns the generic mana cost due (`0` for Plot).
    pub fn cast_from_exile(
        &mut self,
        actor: PlayerId,
        current_turn: u32,
        sorcery_speed: bool,
    ) -> Result<u32, ExiledPlanError> {
        if actor != self.owner {
            return Err(ExiledPlanError::NotOwner {
                actor,
                owner: self.owner,
            });
        }
        if self.consumed {
            return Err(ExiledPlanError::AlreadyCast {
                object_id: self.object_id,
            });
        }
        if current_turn <= self.exiled_on_turn {
            return Err(ExiledPlanError::SameTurnForbidden {
                current_turn,
                exiled_on_turn: self.exiled_on_turn,
            });
        }
        if self.kind == ExiledPlanKind::Plot && !sorcery_speed {
            return Err(ExiledPlanError::PlotRequiresSorcerySpeed {
                object_id: self.object_id,
            });
        }
        self.consumed = true;
        Ok(self.later_generic_cost)
    }
}

// ---------------------------------------------------------------------------
// 2. Double-Faced Cards (TDFC / MDFC) & Meld (CR 712 / CR 701.28)
// ---------------------------------------------------------------------------

/// Errors emitted when attempting an illegal TDFC transform (CR 712.14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TdfcTransformError {
    /// A permanent cannot transform into an instant or sorcery face (CR 712.14a).
    #[error("cannot transform permanent into instant or sorcery back face")]
    BackFaceIsInstantOrSorcery,
}

/// Toggles a TDFC face between Front and Back, rejecting instant/sorcery back faces.
pub fn try_transform_tdfc(
    state: &mut DfcState,
    back_is_instant_or_sorcery: bool,
) -> Result<DfcFace, TdfcTransformError> {
    if state.current_face == DfcFace::Front && back_is_instant_or_sorcery {
        return Err(TdfcTransformError::BackFaceIsInstantOrSorcery);
    }
    state.current_face = state.current_face.opposite();
    state.transform_count = state.transform_count.saturating_add(1);
    Ok(state.current_face)
}

/// Player choice when casting or playing a Modal Double-Faced Card (CR 712.11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MdfcChoice {
    /// Cast front face as a spell.
    FrontSpell,
    /// Cast back face as a spell.
    BackSpell,
    /// Play back face as a land (no stack, mana value 0).
    BackLand,
}

/// Minimal MDFC descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MdfcCardSpec {
    /// Front face name.
    pub front_name: String,
    /// Back face name.
    pub back_name: String,
    /// Front face mana value.
    pub front_mv: u32,
    /// Back face mana value (`0` if land).
    pub back_mv: u32,
    /// Whether the back face is a land card.
    pub back_is_land: bool,
}

/// Errors returned when playing an MDFC with an incompatible face choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MdfcError {
    /// Requested playing back face as a land when it is not a land.
    #[error("MDFC back face is not a land")]
    BackFaceNotLand,
    /// Requested casting a land back face as a spell.
    #[error("MDFC land back face cannot be cast as a spell")]
    BackFaceIsLand,
}

/// Resolves choosing a face of an MDFC (`(face_name, mana_value, destination_zone)`).
pub fn cast_or_play_mdfc(
    spec: &MdfcCardSpec,
    choice: MdfcChoice,
) -> Result<(String, u32, ZoneKind), MdfcError> {
    match choice {
        MdfcChoice::FrontSpell => Ok((spec.front_name.clone(), spec.front_mv, ZoneKind::Stack)),
        MdfcChoice::BackSpell => {
            if spec.back_is_land {
                return Err(MdfcError::BackFaceIsLand);
            }
            Ok((spec.back_name.clone(), spec.back_mv, ZoneKind::Stack))
        }
        MdfcChoice::BackLand => {
            if !spec.back_is_land {
                return Err(MdfcError::BackFaceNotLand);
            }
            Ok((spec.back_name.clone(), 0, ZoneKind::Battlefield))
        }
    }
}

/// Runtime state tracking two cards melded into one permanent (CR 701.28 / CR 712.21).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeldPairState {
    /// First meld component card ID.
    pub part_a: ObjectId,
    /// Second meld component card ID.
    pub part_b: ObjectId,
    /// Combined melded permanent object ID on the battlefield.
    pub melded_id: ObjectId,
    /// Whether the pair is currently melded on the battlefield.
    pub is_melded: bool,
}

impl MeldPairState {
    /// Exiles both halves and enters them melded as `melded_id` (CR 701.28a).
    #[must_use]
    pub const fn meld(part_a: ObjectId, part_b: ObjectId, melded_id: ObjectId) -> Self {
        Self {
            part_a,
            part_b,
            melded_id,
            is_melded: true,
        }
    }

    /// Splits a melded permanent leaving the battlefield back into its 2 component cards.
    pub const fn leave_battlefield(&mut self, destination: ZoneKind) -> [(ObjectId, ZoneKind); 2] {
        self.is_melded = false;
        [(self.part_a, destination), (self.part_b, destination)]
    }
}

// ---------------------------------------------------------------------------
// 3. Predefined Artifact & Enchantment Tokens (CR 111.10 / CR 303.4n)
// ---------------------------------------------------------------------------

/// Canonical predefined tokens defined in CR 111.10.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PredefinedTokenKind {
    Food,
    Clue,
    Treasure,
    Blood,
    Map,
    Role(String),
}

/// Activation cost summary for a predefined token ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PredefinedTokenCost {
    /// Generic mana required.
    pub generic_mana: u32,
    /// Whether `{T}` is required.
    pub requires_tap: bool,
    /// Whether discarding a card is required.
    pub requires_discard: bool,
    /// Whether sacrificing the token is required.
    pub requires_sacrifice: bool,
}

/// Resolution effect summary for a predefined token ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PredefinedTokenEffect {
    GainLife(u32),
    DrawCards(u32),
    AddAnyColorMana(u32),
    DiscardThenDraw,
    Explore,
    AttachRoleAura,
}

/// Returns the CR 111.10 activation cost for `kind`.
#[must_use]
pub const fn predefined_token_cost(kind: &PredefinedTokenKind) -> PredefinedTokenCost {
    match kind {
        PredefinedTokenKind::Food => PredefinedTokenCost {
            generic_mana: 2,
            requires_tap: true,
            requires_discard: false,
            requires_sacrifice: true,
        },
        PredefinedTokenKind::Clue => PredefinedTokenCost {
            generic_mana: 2,
            requires_tap: false,
            requires_discard: false,
            requires_sacrifice: true,
        },
        PredefinedTokenKind::Treasure => PredefinedTokenCost {
            generic_mana: 0,
            requires_tap: true,
            requires_discard: false,
            requires_sacrifice: true,
        },
        PredefinedTokenKind::Blood => PredefinedTokenCost {
            generic_mana: 1,
            requires_tap: true,
            requires_discard: true,
            requires_sacrifice: true,
        },
        PredefinedTokenKind::Map => PredefinedTokenCost {
            generic_mana: 1,
            requires_tap: true,
            requires_discard: false,
            requires_sacrifice: true,
        },
        PredefinedTokenKind::Role(_) => PredefinedTokenCost {
            generic_mana: 0,
            requires_tap: false,
            requires_discard: false,
            requires_sacrifice: false,
        },
    }
}

/// Returns the CR 111.10 resolution effect for `kind`.
#[must_use]
pub const fn predefined_token_effect(kind: &PredefinedTokenKind) -> PredefinedTokenEffect {
    match kind {
        PredefinedTokenKind::Food => PredefinedTokenEffect::GainLife(3),
        PredefinedTokenKind::Clue => PredefinedTokenEffect::DrawCards(1),
        PredefinedTokenKind::Treasure => PredefinedTokenEffect::AddAnyColorMana(1),
        PredefinedTokenKind::Blood => PredefinedTokenEffect::DiscardThenDraw,
        PredefinedTokenKind::Map => PredefinedTokenEffect::Explore,
        PredefinedTokenKind::Role(_) => PredefinedTokenEffect::AttachRoleAura,
    }
}

/// Tracks CR 303.4n Role Aura uniqueness (at most one Role per controller per creature).
/// Uses nested maps keyed by scalar IDs so `serde_json` round-trips cleanly.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleAuraRegistry {
    active_roles: BTreeMap<ObjectId, BTreeMap<PlayerId, ObjectId>>,
}

impl RoleAuraRegistry {
    /// Creates an empty Role registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Attaches a Role Aura token `role_id` controlled by `controller` onto `creature_id`.
    /// Returns the previous Role token ID removed to the graveyard by CR 303.4n, if any.
    pub fn attach_role(
        &mut self,
        creature_id: ObjectId,
        controller: PlayerId,
        role_id: ObjectId,
    ) -> Option<ObjectId> {
        self.active_roles
            .entry(creature_id)
            .or_default()
            .insert(controller, role_id)
    }

    /// Returns the active Role Aura ID controlled by `controller` on `creature_id`, if any.
    #[must_use]
    pub fn active_role(&self, creature_id: ObjectId, controller: PlayerId) -> Option<ObjectId> {
        self.active_roles
            .get(&creature_id)
            .and_then(|m| m.get(&controller))
            .copied()
    }
}

// ---------------------------------------------------------------------------
// 4. Attack/Block Restrictions, Requirements & Evasion (CR 508.1 / CR 509.1)
// ---------------------------------------------------------------------------

/// Static restriction preventing a permanent from attacking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AttackRestrictionKind {
    #[default]
    None,
    Defender,
    CantAttackEffect,
}

/// Profile of a candidate attacking permanent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttackerProfile {
    /// Whether the permanent is currently a creature.
    pub is_creature: bool,
    /// Whether the creature is summoning sick (CR 302.6).
    pub summoning_sick: bool,
    /// Whether the creature has Haste (CR 702.10).
    pub has_haste: bool,
    /// Any static attack restriction.
    pub restriction: AttackRestrictionKind,
}

/// Optional attack tax requirement (Propaganda / Ghostly Prison pattern).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AttackTaxCheck {
    /// Generic mana required to attack this defender.
    pub required_mana: u32,
    /// Generic mana available to pay the attack tax.
    pub available_mana: u32,
}

/// Reason attacking a defender was rejected (CR 508.1c-d).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AttackDenialReason {
    #[error("non-creature permanent cannot attack")]
    NotCreature,
    #[error("creature with Defender cannot attack")]
    HasDefender,
    #[error("creature has summoning sickness and lacks Haste")]
    SummoningSickness,
    #[error("creature cannot attack due to restriction effect")]
    CantAttackEffect,
    #[error("cannot pay attack tax: need {required}, have {available}")]
    InsufficientAttackTax { required: u32, available: u32 },
}

/// Checks whether `attacker` may legally attack a defender requiring `tax` (CR 508.1c-d).
pub fn check_may_attack_defender(
    attacker: AttackerProfile,
    tax: AttackTaxCheck,
) -> Result<(), AttackDenialReason> {
    if !attacker.is_creature {
        return Err(AttackDenialReason::NotCreature);
    }
    match attacker.restriction {
        AttackRestrictionKind::Defender => return Err(AttackDenialReason::HasDefender),
        AttackRestrictionKind::CantAttackEffect => {
            return Err(AttackDenialReason::CantAttackEffect);
        }
        AttackRestrictionKind::None => {}
    }
    if attacker.summoning_sick && !attacker.has_haste {
        return Err(AttackDenialReason::SummoningSickness);
    }
    if tax.available_mana < tax.required_mana {
        return Err(AttackDenialReason::InsufficientAttackTax {
            required: tax.required_mana,
            available: tax.available_mana,
        });
    }
    Ok(())
}

/// Evasion or blocking-requirement ability on an attacking creature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvasionKind {
    Flying,
    Shadow,
    Horsemanship,
    Fear,
    Intimidate,
    Skulk,
    CantBeBlocked,
    MustBeBlockedIfAble,
}

/// Blocker traits consulted during evasion checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockerCapability {
    Flying,
    Reach,
    Shadow,
    Horsemanship,
    ArtifactCreature,
}

/// Descriptor for a candidate blocking creature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvasionBlockerProfile {
    /// Blocker power (consulted by Skulk).
    pub power: i32,
    /// Blocker color mask (consulted by Fear and Intimidate).
    pub colors: ColorIdentity,
    /// Relevant evasion-answering capabilities.
    pub capabilities: BTreeSet<BlockerCapability>,
}

/// Evaluates whether `blocker` may legally block an attacker with `evasion` (CR 509.1b).
#[must_use]
pub fn evasion_allows_block(
    evasion: EvasionKind,
    attacker_colors: ColorIdentity,
    attacker_power: i32,
    blocker: &EvasionBlockerProfile,
) -> bool {
    match evasion {
        EvasionKind::Flying => {
            blocker.capabilities.contains(&BlockerCapability::Flying)
                || blocker.capabilities.contains(&BlockerCapability::Reach)
        }
        EvasionKind::Shadow => blocker.capabilities.contains(&BlockerCapability::Shadow),
        EvasionKind::Horsemanship => blocker
            .capabilities
            .contains(&BlockerCapability::Horsemanship),
        EvasionKind::Fear => {
            blocker
                .capabilities
                .contains(&BlockerCapability::ArtifactCreature)
                || blocker.colors.contains(Color::Black)
        }
        EvasionKind::Intimidate => {
            blocker
                .capabilities
                .contains(&BlockerCapability::ArtifactCreature)
                || (blocker.colors.bits() & attacker_colors.bits()) != 0
        }
        EvasionKind::Skulk => blocker.power <= attacker_power,
        EvasionKind::CantBeBlocked => false,
        EvasionKind::MustBeBlockedIfAble => true,
    }
}
