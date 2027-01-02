//! Wave N clean-room MTG/Commander mechanics kernel (`g168_mutate_daynight_dungeons_costs`).
//!
//! Covers 4 CR-cited mechanic clusters while reusing existing `ef-mtg-rules` types:
//! 1. **Mutate / Bestow / Reconfigure / Living Weapon / For Mirrodin!**
//!    (CR 702.140, 702.103, 702.151, 702.92, 702.163) reusing [`MergedPermanent`],
//!    [`MutateComponent`], [`AttachmentKind`], and [`AttachmentRegistry`].
//! 2. **Daybound / Nightbound / Disturb / Craft / Transforming DFCs**
//!    (CR 702.145, 702.146, 702.167, 712) reusing [`DayNightController`], [`DayNightState`],
//!    [`DfcFace`], [`DfcState`], and [`try_transform_tdfc`].
//! 3. **Dungeons & Venture / The Ring Tempts You / Class & Case Enchantments**
//!    (CR 309, 701.46, 701.52, 716, 719) reusing [`ClassEnchantment`], [`RulesInitiativeState`],
//!    [`RulesUndercityRoom`], [`UndercityBranch`], and [`undercity_next_room`].
//! 4. **Split Second / Phyrexian Mana / Improvise / Emerge / Undaunted / Assist**
//!    (CR 702.61, 107.4f, 702.126, 702.119, 702.125, 702.132) reusing [`ManaCost`],
//!    [`ManaPool`], [`ManaSymbol`], and [`ManaUnit`].

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::commander::{RulesInitiativeState, RulesUndercityRoom};
use crate::dfc::{DfcFace, DfcState};
use crate::g155_attachments_daynight_xspells::DayNightController;
use crate::g158_morph_mutate_classes_split::{
    ClassEnchantment, UndercityBranch, undercity_next_room,
};
use crate::g159_mutate_copy_mana_combat::{
    MergedPermanent, MutateComponent, MutateError, MutatePlacement, MutateResolution,
};
use crate::g160_suspect_dfc_tokens_evasion::{TdfcTransformError, try_transform_tdfc};
use crate::ids::{ObjectId, PlayerId};
use crate::mana::{Color, ManaCost, ManaError, ManaPool, ManaSymbol, ManaUnit};
use crate::random_and_choices::DayNightState;
use crate::zones::{AttachmentKind, AttachmentRegistry, ZoneKind};

// ============================================================================
// 1. Mutate / Bestow / Reconfigure / Living Weapon / For Mirrodin!
//    (CR 702.140, 702.103, 702.151, 702.92, 702.163)
// ============================================================================

/// Outcome of resolving a Mutate spell against a target permanent (CR 702.140 / CR 727).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutateMergeOutcome {
    /// Underlying resolution (`Merged` or `ResolvedSeparatelyAsCreature`).
    pub resolution: MutateResolution,
    /// Topmost card name after resolution.
    pub top_name: String,
    /// Effective P/T of the topmost card.
    pub top_pt: (i32, i32),
    /// Total component count inside the merged stack.
    pub stack_depth: usize,
    /// Combined rules abilities from all components.
    pub abilities: Vec<String>,
}

/// Resolves a Mutate spell onto `target` and summarizes the resulting merged permanent.
pub fn resolve_mutate_merge(
    target: &mut MergedPermanent,
    incoming: MutateComponent,
    placement: MutatePlacement,
    target_present: bool,
) -> Result<MutateMergeOutcome, MutateError> {
    let resolution = target.resolve_mutate(incoming, placement, target_present)?;
    match &resolution {
        MutateResolution::Merged => Ok(MutateMergeOutcome {
            resolution,
            top_name: target.top().name.clone(),
            top_pt: (target.top().power, target.top().toughness),
            stack_depth: target.components.len(),
            abilities: target.merged_abilities(),
        }),
        MutateResolution::ResolvedSeparatelyAsCreature(comp) => Ok(MutateMergeOutcome {
            top_name: comp.name.clone(),
            top_pt: (comp.power, comp.toughness),
            stack_depth: 1,
            abilities: comp.abilities.clone(),
            resolution,
        }),
    }
}

/// Current mode of a permanent cast with Bestow (CR 702.103).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BestowMode {
    /// Attached to a creature as an Aura enchantment (not a creature).
    AttachedAura(ObjectId),
    /// Unattached enchantment creature on the battlefield.
    EnchantmentCreature,
}

/// Runtime state for a Bestow permanent (CR 702.103).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BestowState {
    /// Object ID of the Bestow permanent.
    pub object_id: ObjectId,
    /// Current mode (`AttachedAura` vs `EnchantmentCreature`).
    pub mode: BestowMode,
}

impl BestowState {
    /// Resolves a Bestow spell targeting `host_id` (CR 702.103b/c/d).
    ///
    /// If the host is missing at resolution, the Bestow spell enters as an unattached
    /// enchantment creature instead of fizzling (CR 702.103d).
    #[must_use]
    pub fn resolve_bestow(
        object_id: ObjectId,
        host_id: ObjectId,
        host_present: bool,
        attachments: &mut AttachmentRegistry,
    ) -> Self {
        if host_present
            && attachments
                .attach(object_id, host_id, AttachmentKind::Aura)
                .is_ok()
        {
            Self {
                object_id,
                mode: BestowMode::AttachedAura(host_id),
            }
        } else {
            Self {
                object_id,
                mode: BestowMode::EnchantmentCreature,
            }
        }
    }

    /// Returns `true` when currently an Aura (and therefore not a creature, CR 702.103b).
    #[must_use]
    pub const fn is_aura(self) -> bool {
        matches!(self.mode, BestowMode::AttachedAura(_))
    }

    /// Returns `true` when currently a creature on the battlefield (CR 702.103f).
    #[must_use]
    pub const fn is_creature(self) -> bool {
        matches!(self.mode, BestowMode::EnchantmentCreature)
    }

    /// Handles the enchanted host leaving the battlefield; reverts to a creature (CR 702.103f).
    pub fn on_host_left_battlefield(&mut self, attachments: &mut AttachmentRegistry) -> bool {
        if matches!(self.mode, BestowMode::AttachedAura(_)) {
            let _ = attachments.unattach(self.object_id);
            self.mode = BestowMode::EnchantmentCreature;
            true
        } else {
            false
        }
    }
}

/// Errors produced by Reconfigure activation attempts (CR 702.151).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ReconfigureError {
    /// Only the Equipment's controller may activate Reconfigure.
    #[error("actor {actor} does not control reconfigure permanent {equipment_id}")]
    NotController {
        /// Equipment permanent ID.
        equipment_id: ObjectId,
        /// Actor player ID.
        actor: PlayerId,
    },
    /// Reconfigure may only be activated as a sorcery (CR 702.151a).
    #[error("reconfigure on {equipment_id} requires sorcery speed")]
    NotSorcerySpeed {
        /// Equipment permanent ID.
        equipment_id: ObjectId,
    },
    /// Cannot attach a Reconfigure Equipment creature to itself (CR 301.5c).
    #[error("reconfigure permanent {equipment_id} cannot attach to itself")]
    SelfAttachment {
        /// Equipment permanent ID.
        equipment_id: ObjectId,
    },
    /// Reconfigure attach target must be another creature you control (CR 702.151a).
    #[error("reconfigure target {host_id} is not a valid controlled creature")]
    InvalidHost {
        /// Target object ID.
        host_id: ObjectId,
    },
    /// Attempted to unattach when not currently attached.
    #[error("reconfigure permanent {equipment_id} is not currently attached")]
    NotAttached {
        /// Equipment permanent ID.
        equipment_id: ObjectId,
    },
}

/// Timing and control context for a Reconfigure activation (CR 702.151a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconfigureContext {
    /// Player attempting to activate Reconfigure.
    pub actor: PlayerId,
    /// Controller of the Reconfigure permanent.
    pub controller: PlayerId,
    /// Whether it is the active player's main phase with an empty stack.
    pub sorcery_speed: bool,
}

/// Runtime state of an Equipment creature with Reconfigure (CR 702.151).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconfigureState {
    /// Object ID of the Reconfigure Equipment creature.
    pub equipment_id: ObjectId,
    /// Host creature currently equipped, if any.
    pub attached_to: Option<ObjectId>,
}

impl ReconfigureState {
    /// Creates an unattached Reconfigure Equipment creature.
    #[must_use]
    pub const fn new(equipment_id: ObjectId) -> Self {
        Self {
            equipment_id,
            attached_to: None,
        }
    }

    /// Returns `true` when the Reconfigure permanent is currently a creature (CR 702.151b).
    #[must_use]
    pub const fn is_creature(self) -> bool {
        self.attached_to.is_none()
    }

    /// Attaches this Reconfigure permanent to `host_id`; stops being a creature while attached.
    pub fn attach(
        &mut self,
        ctx: ReconfigureContext,
        host_id: ObjectId,
        host_is_valid_controlled_creature: bool,
        attachments: &mut AttachmentRegistry,
    ) -> Result<(), ReconfigureError> {
        if ctx.actor != ctx.controller {
            return Err(ReconfigureError::NotController {
                equipment_id: self.equipment_id,
                actor: ctx.actor,
            });
        }
        if !ctx.sorcery_speed {
            return Err(ReconfigureError::NotSorcerySpeed {
                equipment_id: self.equipment_id,
            });
        }
        if host_id == self.equipment_id {
            return Err(ReconfigureError::SelfAttachment {
                equipment_id: self.equipment_id,
            });
        }
        if !host_is_valid_controlled_creature {
            return Err(ReconfigureError::InvalidHost { host_id });
        }
        if attachments
            .attach(self.equipment_id, host_id, AttachmentKind::Equipment)
            .is_err()
        {
            return Err(ReconfigureError::SelfAttachment {
                equipment_id: self.equipment_id,
            });
        }
        self.attached_to = Some(host_id);
        Ok(())
    }

    /// Unattaches this Reconfigure permanent at sorcery speed; resumes being a creature.
    pub fn unattach(
        &mut self,
        ctx: ReconfigureContext,
        attachments: &mut AttachmentRegistry,
    ) -> Result<ObjectId, ReconfigureError> {
        if ctx.actor != ctx.controller {
            return Err(ReconfigureError::NotController {
                equipment_id: self.equipment_id,
                actor: ctx.actor,
            });
        }
        if !ctx.sorcery_speed {
            return Err(ReconfigureError::NotSorcerySpeed {
                equipment_id: self.equipment_id,
            });
        }
        let Some(former) = self.attached_to.take() else {
            return Err(ReconfigureError::NotAttached {
                equipment_id: self.equipment_id,
            });
        };
        let _ = attachments.unattach(self.equipment_id);
        Ok(former)
    }

    /// Detaches automatically if the equipped host leaves the battlefield (CR 704.5n).
    pub fn on_host_left_battlefield(&mut self, attachments: &mut AttachmentRegistry) -> bool {
        if self.attached_to.take().is_some() {
            let _ = attachments.unattach(self.equipment_id);
            true
        } else {
            false
        }
    }
}

/// Auto-token Equipment keyword variants (CR 702.92 Living Weapon, CR 702.163 For Mirrodin!).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LivingEquipmentKind {
    /// Living Weapon (CR 702.92): creates a 0/0 black Phyrexian Germ token.
    LivingWeapon,
    /// For Mirrodin! (CR 702.163): creates a 2/2 red Rebel token.
    ForMirrodin,
}

impl LivingEquipmentKind {
    /// Base `(power, toughness)` of the created token.
    #[must_use]
    pub const fn token_base_pt(self) -> (i32, i32) {
        match self {
            Self::LivingWeapon => (0, 0),
            Self::ForMirrodin => (2, 2),
        }
    }

    /// Canonical token subtype label.
    #[must_use]
    pub const fn token_subtype(self) -> &'static str {
        match self {
            Self::LivingWeapon => "Phyrexian Germ",
            Self::ForMirrodin => "Rebel",
        }
    }
}

/// Outcome of resolving a Living Weapon or For Mirrodin! ETB trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LivingEquipmentOutcome {
    /// Equipment object ID.
    pub equipment_id: ObjectId,
    /// Created token object ID.
    pub token_id: ObjectId,
    /// Base P/T of the created token.
    pub token_base_pt: (i32, i32),
    /// Effective P/T after the Equipment's toughness bonus is applied.
    pub token_effective_pt: (i32, i32),
    /// Whether the token survives CR 704.5f immediately after attachment.
    pub token_survives_sba: bool,
}

/// Creates the Living Weapon or For Mirrodin! token and attaches the Equipment atomically.
#[must_use]
pub fn resolve_living_equipment_etb(
    kind: LivingEquipmentKind,
    equipment_id: ObjectId,
    token_id: ObjectId,
    bonus_pt: (i32, i32),
    attachments: &mut AttachmentRegistry,
) -> LivingEquipmentOutcome {
    let base = kind.token_base_pt();
    let _ = attachments.attach(equipment_id, token_id, AttachmentKind::Equipment);
    let effective = (
        base.0.saturating_add(bonus_pt.0),
        base.1.saturating_add(bonus_pt.1),
    );
    LivingEquipmentOutcome {
        equipment_id,
        token_id,
        token_base_pt: base,
        token_effective_pt: effective,
        token_survives_sba: effective.1 > 0,
    }
}

/// Checks whether a Living Weapon Germ / For Mirrodin! Rebel survives unattaching (CR 704.5f).
#[must_use]
pub const fn living_equipment_token_survives_detach(
    kind: LivingEquipmentKind,
    external_toughness_bonus: i32,
) -> bool {
    kind.token_base_pt()
        .1
        .saturating_add(external_toughness_bonus)
        > 0
}

// ============================================================================
// 2. Daybound / Nightbound / Disturb / Craft / Transforming DFCs
//    (CR 702.145, 702.146, 702.167, 712)
// ============================================================================

/// Registers a Daybound or Nightbound permanent entering the battlefield (CR 702.145b/d/f).
///
/// When global day/night is [`DayNightState::Neither`], a Daybound permanent initializes
/// `Day` and a Nightbound permanent initializes `Night`.
pub fn enter_daybound_or_nightbound(
    controller: &mut DayNightController,
    object_id: ObjectId,
    entering_as_nightbound: bool,
) -> DayNightState {
    if controller.state() == DayNightState::Neither {
        if entering_as_nightbound {
            let _ = controller.set_nighttime();
        } else {
            let _ = controller.set_daytime();
        }
    }
    controller.register_permanent(object_id);
    controller.state()
}

/// Errors produced when casting a card via Disturb (CR 702.146).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DisturbError {
    /// Disturb may only be cast from the owner's graveyard (CR 702.146a).
    #[error("disturb cast requires graveyard origin, got {origin:?}")]
    NotInGraveyard {
        /// Actual zone of the card.
        origin: ZoneKind,
    },
    /// Disturb cannot be cast if the card has already been cast via Disturb once and left.
    #[error("card {object_id} is already transformed on the battlefield")]
    AlreadyOnBattlefield {
        /// Object ID of the card.
        object_id: ObjectId,
    },
}

/// Runtime state of a permanent cast transformed via Disturb (CR 702.146b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisturbPermanent {
    /// Object ID of the transformed permanent.
    pub object_id: ObjectId,
    /// Active face (`DfcFace::Back` when cast via Disturb).
    pub face: DfcFace,
    /// Whether CR 702.146b replacement exiles it if it would go to a graveyard.
    pub exile_instead_of_graveyard: bool,
}

impl DisturbPermanent {
    /// Casts a card with Disturb transformed from the graveyard onto its back face.
    pub fn cast_from_graveyard(
        object_id: ObjectId,
        origin: ZoneKind,
    ) -> Result<Self, DisturbError> {
        if origin == ZoneKind::Battlefield {
            return Err(DisturbError::AlreadyOnBattlefield { object_id });
        }
        if origin != ZoneKind::Graveyard {
            return Err(DisturbError::NotInGraveyard { origin });
        }
        Ok(Self {
            object_id,
            face: DfcFace::Back,
            exile_instead_of_graveyard: true,
        })
    }

    /// Routes this permanent leaving the battlefield (CR 702.146b: graveyard -> exile).
    #[must_use]
    pub const fn route_destination(self, attempted: ZoneKind) -> ZoneKind {
        if self.exile_instead_of_graveyard && matches!(attempted, ZoneKind::Graveyard) {
            ZoneKind::Exile
        } else {
            attempted
        }
    }
}

/// Material descriptor passed into a Craft activation (CR 702.167).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CraftMaterial {
    /// Object ID of the material card/permanent.
    pub object_id: ObjectId,
    /// Zone from which it is exiled (`Battlefield` or `Graveyard`).
    pub source_zone: ZoneKind,
    /// Material type tag (e.g., `"Artifact"`, `"Creature"`, `"Island"`).
    pub tag: String,
}

/// Errors produced by Craft activations (CR 702.167).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CraftError {
    /// Craft may only be activated as a sorcery (CR 702.167a).
    #[error("craft ability on {source_id} may only be activated at sorcery speed")]
    NotSorcerySpeed {
        /// Source permanent ID.
        source_id: ObjectId,
    },
    /// Already transformed back face cannot be crafted again.
    #[error("craft permanent {source_id} is already transformed")]
    AlreadyCrafted {
        /// Source permanent ID.
        source_id: ObjectId,
    },
    /// Insufficient valid materials exiled.
    #[error("craft requires at least {required} materials, got {provided}")]
    InsufficientMaterials {
        /// Required material count.
        required: usize,
        /// Provided material count.
        provided: usize,
    },
    /// Material came from a zone outside battlefield/graveyard.
    #[error("craft material {object_id} cannot be exiled from {zone:?}")]
    InvalidMaterialZone {
        /// Material object ID.
        object_id: ObjectId,
        /// Disallowed origin zone.
        zone: ZoneKind,
    },
    /// Material tag did not match the Craft requirement.
    #[error("craft material {object_id} tag {actual} does not match required {expected}")]
    MismatchedTag {
        /// Material object ID.
        object_id: ObjectId,
        /// Required tag.
        expected: String,
        /// Actual tag.
        actual: String,
    },
    /// Duplicate material object ID supplied.
    #[error("duplicate craft material {object_id}")]
    DuplicateMaterial {
        /// Duplicated object ID.
        object_id: ObjectId,
    },
    /// Underlying DFC cannot transform into an instant or sorcery back face.
    #[error("craft transform rejected: {0}")]
    InvalidTransform(#[from] TdfcTransformError),
}

/// Outcome of resolving a Craft activation (CR 702.167).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CraftOutcome {
    /// Source permanent object ID (exiled and returned transformed).
    pub source_id: ObjectId,
    /// Object IDs of exiled materials linked to the transformed permanent.
    pub exiled_material_ids: Vec<ObjectId>,
    /// Active face after Craft returns (`DfcFace::Back`).
    pub active_face: DfcFace,
    /// Effective mana value per CR 712.8e (always front face's mana value).
    pub effective_mana_value: i32,
}

/// Activates and resolves a Craft ability on `dfc` (CR 702.167).
///
/// Validates sorcery speed, minimum material count, allowed zones (`Battlefield` or
/// `Graveyard`), tag matching, and deduplication before returning the permanent transformed.
pub fn resolve_craft_ability(
    source_id: ObjectId,
    dfc: &mut DfcState,
    sorcery_speed: bool,
    required_tag: &str,
    required_count: usize,
    materials: &[CraftMaterial],
) -> Result<CraftOutcome, CraftError> {
    if !sorcery_speed {
        return Err(CraftError::NotSorcerySpeed { source_id });
    }
    if dfc.current_face == DfcFace::Back {
        return Err(CraftError::AlreadyCrafted { source_id });
    }
    if materials.len() < required_count {
        return Err(CraftError::InsufficientMaterials {
            required: required_count,
            provided: materials.len(),
        });
    }
    let mut seen = BTreeSet::new();
    let mut exiled_material_ids = Vec::with_capacity(materials.len());
    for mat in materials {
        if !matches!(mat.source_zone, ZoneKind::Battlefield | ZoneKind::Graveyard) {
            return Err(CraftError::InvalidMaterialZone {
                object_id: mat.object_id,
                zone: mat.source_zone,
            });
        }
        if !mat.tag.eq_ignore_ascii_case(required_tag) {
            return Err(CraftError::MismatchedTag {
                object_id: mat.object_id,
                expected: required_tag.to_owned(),
                actual: mat.tag.clone(),
            });
        }
        if !seen.insert(mat.object_id) {
            return Err(CraftError::DuplicateMaterial {
                object_id: mat.object_id,
            });
        }
        exiled_material_ids.push(mat.object_id);
    }
    let active_face = try_transform_tdfc(dfc, false)?;
    Ok(CraftOutcome {
        source_id,
        exiled_material_ids,
        active_face,
        effective_mana_value: dfc.effective_mana_value(),
    })
}

// ============================================================================
// 3. Dungeons & Venture / The Ring Tempts You / Class & Case Enchantments
//    (CR 309, 701.46, 701.52, 716, 719)
// ============================================================================

/// Classic AFR dungeons entered via "venture into the dungeon" (CR 309.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassicDungeon {
    /// Lost Mine of Phandelver (4 rooms deep).
    LostMineOfPhandelver,
    /// Dungeon of the Mad Mage (7 rooms deep).
    DungeonOfTheMadMage,
    /// Tomb of Annihilation (4 rooms deep).
    TombOfAnnihilation,
}

/// Choice of doorway when a dungeon room branches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DungeonBranch {
    /// Leftmost outgoing doorway.
    Left,
    /// Rightmost (or middle/default) outgoing doorway.
    Right,
}

/// Outcome of a single Venture step (CR 701.46).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VentureOutcome {
    /// Active dungeon entered or progressed.
    pub dungeon: ClassicDungeon,
    /// Room entered, or `None` if the venture completed the dungeon.
    pub room_entered: Option<&'static str>,
    /// Whether this step completed the dungeon (CR 309.6).
    pub completed: bool,
    /// Total classic dungeons completed by this player.
    pub completed_total: u32,
}

/// Deterministic classic dungeon tracker for a single player (CR 309).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DungeonProgressState {
    /// Current dungeon in the command zone, if any.
    pub active_dungeon: Option<ClassicDungeon>,
    /// Current room index/name inside `active_dungeon`.
    pub current_room: Option<String>,
    /// Total completed dungeon runs.
    pub completed_count: u32,
}

impl DungeonProgressState {
    /// Creates an empty dungeon tracker.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            active_dungeon: None,
            current_room: None,
            completed_count: 0,
        }
    }

    /// Ventures one step (CR 701.46). If no dungeon is active, enters `default_dungeon`.
    pub fn venture(
        &mut self,
        default_dungeon: ClassicDungeon,
        branch: DungeonBranch,
    ) -> VentureOutcome {
        let dungeon = self.active_dungeon.unwrap_or(default_dungeon);
        let next = match self.current_room.as_deref() {
            None => Some(classic_first_room(dungeon)),
            Some(room) => classic_next_room(dungeon, room, branch),
        };
        if let Some(next_room) = next {
            self.active_dungeon = Some(dungeon);
            self.current_room = Some(next_room.to_owned());
            VentureOutcome {
                dungeon,
                room_entered: Some(next_room),
                completed: false,
                completed_total: self.completed_count,
            }
        } else {
            self.active_dungeon = None;
            self.current_room = None;
            self.completed_count = self.completed_count.saturating_add(1);
            VentureOutcome {
                dungeon,
                room_entered: None,
                completed: true,
                completed_total: self.completed_count,
            }
        }
    }
}

const fn classic_first_room(dungeon: ClassicDungeon) -> &'static str {
    match dungeon {
        ClassicDungeon::LostMineOfPhandelver => "Cave Entrance",
        ClassicDungeon::DungeonOfTheMadMage => "Yawning Portal",
        ClassicDungeon::TombOfAnnihilation => "Trapped Entry",
    }
}

fn classic_next_room(
    dungeon: ClassicDungeon,
    room: &str,
    branch: DungeonBranch,
) -> Option<&'static str> {
    match (dungeon, room, branch) {
        (ClassicDungeon::LostMineOfPhandelver, "Cave Entrance", DungeonBranch::Left) => {
            Some("Goblin Lair")
        }
        (ClassicDungeon::LostMineOfPhandelver, "Cave Entrance", DungeonBranch::Right) => {
            Some("Mine Tunnels")
        }
        (ClassicDungeon::LostMineOfPhandelver, "Goblin Lair", DungeonBranch::Left) => {
            Some("Storeroom")
        }
        (ClassicDungeon::LostMineOfPhandelver, "Goblin Lair", DungeonBranch::Right) => {
            Some("Dark Pool")
        }
        (ClassicDungeon::LostMineOfPhandelver, "Mine Tunnels", DungeonBranch::Left) => {
            Some("Dark Pool")
        }
        (ClassicDungeon::LostMineOfPhandelver, "Mine Tunnels", DungeonBranch::Right) => {
            Some("Fungi Cavern")
        }
        (ClassicDungeon::LostMineOfPhandelver, "Storeroom" | "Dark Pool" | "Fungi Cavern", _) => {
            Some("Temple of Dumathoin")
        }
        (ClassicDungeon::DungeonOfTheMadMage, "Yawning Portal", _) => Some("Dungeon Level"),
        (ClassicDungeon::DungeonOfTheMadMage, "Dungeon Level", DungeonBranch::Left) => {
            Some("Goblin Bazaar")
        }
        (ClassicDungeon::DungeonOfTheMadMage, "Dungeon Level", DungeonBranch::Right) => {
            Some("Twisted Caverns")
        }
        (ClassicDungeon::DungeonOfTheMadMage, "Goblin Bazaar" | "Twisted Caverns", _) => {
            Some("Lost Level")
        }
        (ClassicDungeon::DungeonOfTheMadMage, "Lost Level", _) => Some("Runestone Caverns"),
        (ClassicDungeon::DungeonOfTheMadMage, "Runestone Caverns", _) => Some("Deep Mines"),
        (ClassicDungeon::DungeonOfTheMadMage, "Deep Mines", _) => Some("Mad Wizard's Lair"),
        (ClassicDungeon::TombOfAnnihilation, "Trapped Entry", DungeonBranch::Left) => {
            Some("Veils of Fear")
        }
        (ClassicDungeon::TombOfAnnihilation, "Trapped Entry", DungeonBranch::Right) => {
            Some("Oubliette")
        }
        (ClassicDungeon::TombOfAnnihilation, "Veils of Fear", _) => Some("Sandfall Cell"),
        (ClassicDungeon::TombOfAnnihilation, "Oubliette", _) => Some("Cradle of the Death God"),
        (ClassicDungeon::TombOfAnnihilation, "Sandfall Cell", _) => Some("Cradle of the Death God"),
        _ => None,
    }
}

/// Steps a player's Undercity progress via [`undercity_next_room`] (CR 309 / CR 725).
#[must_use]
pub const fn venture_undercity_branch(
    current: RulesUndercityRoom,
    branch: UndercityBranch,
) -> Option<RulesUndercityRoom> {
    undercity_next_room(current, branch)
}

/// Takes the Initiative using [`RulesInitiativeState`] (CR 725).
pub fn claim_initiative_room(
    state: &mut RulesInitiativeState,
    player: PlayerId,
) -> Option<RulesUndercityRoom> {
    state.take_initiative(player)
}

/// Authoritative runtime state for "The Ring tempts you" (CR 701.52).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RingTemptsState {
    /// Total times the Ring has tempted this player (max unlocked tier is capped at 4).
    pub tempt_count: u32,
    /// Currently chosen Ring-bearer creature, if any.
    pub ring_bearer: Option<ObjectId>,
}

impl RingTemptsState {
    /// Creates an untempted Ring state.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            tempt_count: 0,
            ring_bearer: None,
        }
    }

    /// Tempts the player, advancing unlocked tiers (capped at 4) and optionally picking a bearer.
    pub fn tempt(&mut self, chosen_bearer: Option<ObjectId>) -> u32 {
        self.tempt_count = self.tempt_count.saturating_add(1);
        self.ring_bearer = chosen_bearer;
        self.unlocked_tier()
    }

    /// Number of unlocked Ring abilities (`0..=4`, CR 701.52c).
    #[must_use]
    pub fn unlocked_tier(self) -> u32 {
        self.tempt_count.min(4)
    }

    /// Returns `true` if the Ring-bearer is legendary (unlocked at tier 1).
    #[must_use]
    pub fn bearer_is_legendary(self) -> bool {
        self.ring_bearer.is_some() && self.unlocked_tier() >= 1
    }

    /// Checks whether a candidate blocker can legally block the Ring-bearer (tier 1 evasion).
    #[must_use]
    pub fn can_block_bearer(self, blocker_power: i32, bearer_power: i32) -> bool {
        if self.ring_bearer.is_none() || self.unlocked_tier() < 1 {
            return true;
        }
        blocker_power <= bearer_power
    }

    /// Returns the life lost by each opponent on combat damage by the Ring-bearer (tier 4).
    #[must_use]
    pub fn combat_damage_opponent_life_loss(self) -> u32 {
        if self.ring_bearer.is_some() && self.unlocked_tier() >= 4 {
            3
        } else {
            0
        }
    }

    /// Clears the Ring-bearer designation when that creature leaves or changes controller.
    pub fn clear_bearer_if_matches(&mut self, object_id: ObjectId) -> bool {
        if self.ring_bearer == Some(object_id) {
            self.ring_bearer = None;
            true
        } else {
            false
        }
    }
}

/// Errors produced by Case enchantment solve checks (CR 719).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CaseError {
    /// A Case's "to solve" trigger only fires at its controller's beginning of end step.
    #[error("case cannot be checked outside its controller's end step")]
    NotControllersEndStep,
}

/// Runtime state for a Case enchantment (CR 719).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseEnchantment {
    /// Display name of the Case.
    pub name: String,
    /// Whether the Case is currently solved (CR 719.3b: once solved, stays solved).
    pub is_solved: bool,
    /// Base static/triggered ability label.
    pub base_ability: String,
    /// Solved bonus ability label (unlocked only when `is_solved`).
    pub solved_ability: String,
}

impl CaseEnchantment {
    /// Creates an unsolved Case enchantment.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        base_ability: impl Into<String>,
        solved_ability: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            is_solved: false,
            base_ability: base_ability.into(),
            solved_ability: solved_ability.into(),
        }
    }

    /// Evaluates the CR 719.3a intervening-if solve trigger at the beginning of end step.
    ///
    /// Returns `true` iff the Case transitioned from unsolved to solved on this check.
    pub fn try_solve_at_end_step(
        &mut self,
        is_controllers_end_step: bool,
        condition_met: bool,
    ) -> Result<bool, CaseError> {
        if !is_controllers_end_step {
            return Err(CaseError::NotControllersEndStep);
        }
        if self.is_solved || !condition_met {
            return Ok(false);
        }
        self.is_solved = true;
        Ok(true)
    }

    /// Active ability labels (base always active; solved added once `is_solved`).
    #[must_use]
    pub fn active_abilities(&self) -> Vec<&str> {
        if self.is_solved {
            vec![self.base_ability.as_str(), self.solved_ability.as_str()]
        } else {
            vec![self.base_ability.as_str()]
        }
    }
}

/// Re-export helper verifying [`ClassEnchantment`] cumulative levels cleanly.
pub fn advance_class_safely(
    class_state: &mut ClassEnchantment,
    sorcery_speed: bool,
    active_is_controller: bool,
) -> Result<usize, crate::g158_morph_mutate_classes_split::LevelError> {
    let _ = class_state.advance_level(sorcery_speed, active_is_controller)?;
    Ok(class_state.active_abilities().len())
}

// ============================================================================
// 4. Split Second / Phyrexian Mana / Improvise / Emerge / Undaunted / Assist
//    (CR 702.61, 107.4f, 702.126, 702.119, 702.125, 702.132)
// ============================================================================

/// Kind of player action attempted while Split Second may be on the stack (CR 702.61).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitSecondActionKind {
    /// Casting a spell (blocked by Split Second).
    CastSpell,
    /// Activating a non-mana activated ability (blocked by Split Second).
    ActivatedAbility,
    /// Activating a mana ability (allowed under CR 702.61b).
    ManaAbility,
    /// Special action such as turning a face-down creature face up (allowed under CR 702.61b).
    SpecialAction,
    /// Triggered ability placed on the stack automatically (allowed under CR 702.61b).
    TriggeredAbility,
}

/// Error returned when an action is forbidden by Split Second (CR 702.61a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("action {action:?} is blocked while a spell with split second is on the stack")]
pub struct SplitSecondError {
    /// Blocked action kind.
    pub action: SplitSecondActionKind,
}

/// Checks whether `action` is legal given whether a spell with Split Second is on the stack.
pub const fn check_action_under_split_second(
    stack_has_split_second: bool,
    action: SplitSecondActionKind,
) -> Result<(), SplitSecondError> {
    if !stack_has_split_second {
        return Ok(());
    }
    match action {
        SplitSecondActionKind::CastSpell | SplitSecondActionKind::ActivatedAbility => {
            Err(SplitSecondError { action })
        }
        SplitSecondActionKind::ManaAbility
        | SplitSecondActionKind::SpecialAction
        | SplitSecondActionKind::TriggeredAbility => Ok(()),
    }
}

/// Player choice for paying a single Phyrexian mana symbol (CR 107.4f).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhyrexianChoice {
    /// Pay one mana of the symbol's color from the pool.
    PayMana,
    /// Pay 2 life instead of mana (requires at least 2 life per CR 119.4).
    PayTwoLife,
}

/// Errors produced by Phyrexian mana payment (CR 107.4f / CR 119.4).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PhyrexianPaymentError {
    /// Fewer choices were provided than Phyrexian symbols in the cost.
    #[error("expected {expected} phyrexian choices, got {provided}")]
    ChoiceCountMismatch {
        /// Number of Phyrexian symbols.
        expected: usize,
        /// Number of choices supplied.
        provided: usize,
    },
    /// Player attempted to pay 2 life with less than 2 life total (CR 119.4).
    #[error("cannot pay 2 life for phyrexian symbol with only {available} life")]
    InsufficientLife {
        /// Player's remaining life total.
        available: i32,
    },
    /// Underlying mana pool payment failed.
    #[error("mana payment failed: {0}")]
    Mana(#[from] ManaError),
}

/// Outcome of atomically paying a cost containing Phyrexian symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhyrexianPaymentOutcome {
    /// Remaining life total after payment.
    pub remaining_life: i32,
    /// Total life spent on Phyrexian symbols.
    pub life_paid: i32,
    /// Number of Phyrexian symbols paid with colored mana.
    pub mana_symbols_paid: u32,
}

/// Atomically pays `cost` using `pool`, `life`, and one [`PhyrexianChoice`] per Phyrexian symbol.
pub fn pay_cost_with_phyrexian(
    pool: &mut ManaPool,
    life: &mut i32,
    cost: &ManaCost,
    choices: &[PhyrexianChoice],
) -> Result<PhyrexianPaymentOutcome, PhyrexianPaymentError> {
    let phyrexian_count = cost
        .symbols
        .iter()
        .filter(|s| matches!(s, ManaSymbol::Phyrexian(_)))
        .count();
    if choices.len() != phyrexian_count {
        return Err(PhyrexianPaymentError::ChoiceCountMismatch {
            expected: phyrexian_count,
            provided: choices.len(),
        });
    }

    let mut remaining_symbols = Vec::with_capacity(cost.symbols.len());
    let mut choice_idx = 0usize;
    let mut life_paid = 0i32;
    let mut mana_symbols_paid = 0u32;

    for &sym in &cost.symbols {
        match sym {
            ManaSymbol::Phyrexian(color) => {
                match choices[choice_idx] {
                    PhyrexianChoice::PayMana => {
                        remaining_symbols.push(ManaSymbol::Colored(color));
                        mana_symbols_paid = mana_symbols_paid.saturating_add(1);
                    }
                    PhyrexianChoice::PayTwoLife => {
                        life_paid = life_paid.saturating_add(2);
                    }
                }
                choice_idx += 1;
            }
            other => remaining_symbols.push(other),
        }
    }

    if *life < life_paid {
        return Err(PhyrexianPaymentError::InsufficientLife { available: *life });
    }

    let mut working_pool = *pool;
    let rewritten = ManaCost::new(remaining_symbols);
    working_pool.spend_cost(&rewritten)?;

    *pool = working_pool;
    *life -= life_paid;
    Ok(PhyrexianPaymentOutcome {
        remaining_life: *life,
        life_paid,
        mana_symbols_paid,
    })
}

/// Errors produced by Improvise cost calculation (CR 702.126).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ImproviseError {
    /// Duplicate artifact ID supplied for tapping.
    #[error("duplicate artifact {object_id} tapped for improvise")]
    DuplicateArtifact {
        /// Duplicated object ID.
        object_id: ObjectId,
    },
    /// Attempted to tap more artifacts than remaining generic mana.
    #[error("cannot tap {tapped} artifacts for only {generic_cost} generic mana")]
    ExcessArtifactsTapped {
        /// Base generic mana cost.
        generic_cost: u32,
        /// Number of artifacts attempted.
        tapped: usize,
    },
}

/// Outcome of applying Improvise (CR 702.126) to a spell's cost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImproviseOutcome {
    /// Remaining generic mana after tapping artifacts.
    pub remaining_generic: u32,
    /// Preserved colored/colorless mana symbols (never reduced by Improvise).
    pub preserved_colored: Vec<Color>,
    /// Number of unique artifacts tapped.
    pub artifacts_tapped: u32,
}

/// Computes the reduced cost after tapping `artifacts_to_tap` for Improvise (CR 702.126a).
pub fn compute_improvise_cost(
    base_generic: u32,
    preserved_colored: &[Color],
    artifacts_to_tap: &[ObjectId],
) -> Result<ImproviseOutcome, ImproviseError> {
    let mut seen = BTreeSet::new();
    for &id in artifacts_to_tap {
        if !seen.insert(id) {
            return Err(ImproviseError::DuplicateArtifact { object_id: id });
        }
    }
    let tapped = u32::try_from(artifacts_to_tap.len()).unwrap_or(u32::MAX);
    if tapped > base_generic {
        return Err(ImproviseError::ExcessArtifactsTapped {
            generic_cost: base_generic,
            tapped: artifacts_to_tap.len(),
        });
    }
    Ok(ImproviseOutcome {
        remaining_generic: base_generic - tapped,
        preserved_colored: preserved_colored.to_vec(),
        artifacts_tapped: tapped,
    })
}

/// Outcome of applying Emerge (CR 702.119) cost reduction from sacrificing a creature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmergeOutcome {
    /// Remaining generic mana (floored at 0).
    pub remaining_generic: u32,
    /// Colored symbols preserved intact.
    pub preserved_colored: Vec<Color>,
    /// Generic reduction applied.
    pub reduction_applied: u32,
}

/// Computes remaining cost after sacrificing a creature with `sacrificed_mv` for Emerge (CR 702.119).
#[must_use]
pub fn compute_emerge_cost(
    emerge_generic: u32,
    preserved_colored: &[Color],
    sacrificed_mv: u32,
) -> EmergeOutcome {
    let reduction_applied = emerge_generic.min(sacrificed_mv);
    EmergeOutcome {
        remaining_generic: emerge_generic - reduction_applied,
        preserved_colored: preserved_colored.to_vec(),
        reduction_applied,
    }
}

/// Computes remaining generic mana cost under Undaunted (CR 702.125: `{1}` less per opponent).
#[must_use]
pub const fn compute_undaunted_cost(base_generic: u32, opponent_count: u32) -> u32 {
    base_generic.saturating_sub(opponent_count)
}

/// Errors produced by Assist generic cost splitting (CR 702.132).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AssistError {
    /// Assistant cannot pay more generic mana than the spell's total generic cost.
    #[error("assist payment {requested} exceeds total generic cost {total_generic}")]
    ExceedsGenericCost {
        /// Total generic mana cost.
        total_generic: u32,
        /// Amount requested from assistant.
        requested: u32,
    },
    /// Assistant does not have enough mana available in pool.
    #[error("assistant needs {requested} generic mana, has {available}")]
    InsufficientAssistantMana {
        /// Requested assist amount.
        requested: u32,
        /// Assistant's available generic/total mana.
        available: u32,
    },
    /// Caster cannot cover the remaining generic balance after assist.
    #[error("caster needs {required} remaining generic mana, has {available}")]
    InsufficientCasterMana {
        /// Remaining balance owed by caster.
        required: u32,
        /// Caster's available mana.
        available: u32,
    },
}

/// Outcome of resolving Assist generic cost payment (CR 702.132).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistOutcome {
    /// Generic mana paid by the caster.
    pub caster_paid: u32,
    /// Generic mana paid by the assisting player.
    pub assistant_paid: u32,
    /// Total generic mana covered.
    pub total_paid: u32,
}

/// Resolves Assist generic cost sharing between caster and another player (CR 702.132a).
pub fn resolve_assist_cost(
    total_generic: u32,
    assistant_contribution: u32,
    assistant_pool: &mut ManaPool,
    caster_pool: &mut ManaPool,
) -> Result<AssistOutcome, AssistError> {
    if assistant_contribution > total_generic {
        return Err(AssistError::ExceedsGenericCost {
            total_generic,
            requested: assistant_contribution,
        });
    }
    if assistant_pool.total() < assistant_contribution {
        return Err(AssistError::InsufficientAssistantMana {
            requested: assistant_contribution,
            available: assistant_pool.total(),
        });
    }
    let caster_owed = total_generic - assistant_contribution;
    if caster_pool.total() < caster_owed {
        return Err(AssistError::InsufficientCasterMana {
            required: caster_owed,
            available: caster_pool.total(),
        });
    }

    let mut working_assist = *assistant_pool;
    let mut working_caster = *caster_pool;
    let assist_cost = ManaCost::new(vec![ManaSymbol::Generic(assistant_contribution)]);
    let caster_cost = ManaCost::new(vec![ManaSymbol::Generic(caster_owed)]);
    if assistant_contribution > 0 && working_assist.spend_cost(&assist_cost).is_err() {
        return Err(AssistError::InsufficientAssistantMana {
            requested: assistant_contribution,
            available: assistant_pool.total(),
        });
    }
    if caster_owed > 0 && working_caster.spend_cost(&caster_cost).is_err() {
        return Err(AssistError::InsufficientCasterMana {
            required: caster_owed,
            available: caster_pool.total(),
        });
    }

    *assistant_pool = working_assist;
    *caster_pool = working_caster;
    Ok(AssistOutcome {
        caster_paid: caster_owed,
        assistant_paid: assistant_contribution,
        total_paid: total_generic,
    })
}

/// Helper building a single-colored mana pool entry for tests and callers.
#[must_use]
pub fn single_color_pool(color: Color, amount: u32) -> ManaPool {
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(color), amount);
    pool
}
