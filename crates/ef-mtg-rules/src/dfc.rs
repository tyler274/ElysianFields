//! Transforming double-faced cards (CR 712).
//!
//! Reference rules:
//! - CR 712.8e: While on the battlefield, a transforming DFC's back face uses the mana value of
//!   its front face.
//! - CR 712.18: Transforming a permanent changes its face while keeping it the exact same object:
//!   object identity, controller, owner, counters, attachments, and tapped/untapped state are all
//!   preserved.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::ids::{CardDefId, ObjectId};
use crate::state::{CounterKind, PermanentState, TapState};

/// Active face of a transforming double-faced permanent (CR 712).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DfcFace {
    /// Front face (default face when entering from a non-transformed source).
    #[default]
    Front,
    /// Back face after transforming.
    Back,
}

impl DfcFace {
    /// Returns the opposite face.
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Front => Self::Back,
            Self::Back => Self::Front,
        }
    }
}

/// Characteristics defining one face of a transforming double-faced card (CR 712).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DfcFaceSpec {
    /// Printed display name of this face.
    pub name: String,
    /// Card definition identifier for this face.
    pub card_def_id: CardDefId,
    /// Printed mana value (back faces inherit front face's mana value per CR 712.8e).
    pub mana_value: i32,
    /// Supertypes (e.g., `"Legendary"`).
    pub supertypes: BTreeSet<String>,
    /// Card types (e.g., `"Creature"`, `"Artifact"`, `"Enchantment"`).
    pub card_types: BTreeSet<String>,
    /// Subtypes (e.g., `"Human"`, `"Pilot"`, `"Armor"`, `"Construct"`).
    pub subtypes: BTreeSet<String>,
    /// Abilities/keyword tags (e.g., `"flying"`, `"haste"`, `"double_strike"`).
    pub abilities: BTreeSet<String>,
    /// Base power when this face is a creature.
    pub power: i32,
    /// Base toughness when this face is a creature.
    pub toughness: i32,
    /// Whether this face is a creature (gates CR 704.5f/g SBAs).
    pub is_creature: bool,
}

impl DfcFaceSpec {
    /// Convenience constructor for a creature DFC face.
    #[must_use]
    pub fn creature(
        name: impl Into<String>,
        card_def_id: CardDefId,
        mana_value: i32,
        power: i32,
        toughness: i32,
    ) -> Self {
        let mut card_types = BTreeSet::new();
        let _ = card_types.insert("Creature".to_owned());
        Self {
            name: name.into(),
            card_def_id,
            mana_value,
            supertypes: BTreeSet::new(),
            card_types,
            subtypes: BTreeSet::new(),
            abilities: BTreeSet::new(),
            power,
            toughness,
            is_creature: true,
        }
    }

    /// Marks this face as `Legendary`.
    #[must_use]
    pub fn legendary(mut self) -> Self {
        let _ = self.supertypes.insert("Legendary".to_owned());
        self
    }

    /// Adds a card type (e.g., `"Artifact"`).
    #[must_use]
    pub fn with_card_type(mut self, card_type: impl Into<String>) -> Self {
        let _ = self.card_types.insert(card_type.into());
        self
    }

    /// Adds a subtype (e.g., `"Pilot"`, `"Construct"`).
    #[must_use]
    pub fn with_subtype(mut self, subtype: impl Into<String>) -> Self {
        let _ = self.subtypes.insert(subtype.into());
        self
    }

    /// Adds an ability/keyword tag (e.g., `"haste"`, `"flying"`).
    #[must_use]
    pub fn with_ability(mut self, ability: impl Into<String>) -> Self {
        let _ = self.abilities.insert(ability.into());
        self
    }
}

/// Authoritative transforming DFC state paired with a permanent (CR 712).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DfcState {
    /// Printed front face specification.
    pub front: DfcFaceSpec,
    /// Printed back face specification.
    pub back: DfcFaceSpec,
    /// Currently visible face.
    pub current_face: DfcFace,
    /// Total number of times this permanent has transformed without leaving the battlefield.
    pub transform_count: u64,
}

impl DfcState {
    /// Creates a new transforming DFC starting on [`DfcFace::Front`].
    #[must_use]
    pub const fn new(front: DfcFaceSpec, back: DfcFaceSpec) -> Self {
        Self {
            front,
            back,
            current_face: DfcFace::Front,
            transform_count: 0,
        }
    }

    /// Returns the currently active face specification.
    #[must_use]
    pub const fn active_face(&self) -> &DfcFaceSpec {
        match self.current_face {
            DfcFace::Front => &self.front,
            DfcFace::Back => &self.back,
        }
    }

    /// Returns the currently hidden (inactive) face specification.
    #[must_use]
    pub const fn inactive_face(&self) -> &DfcFaceSpec {
        match self.current_face {
            DfcFace::Front => &self.back,
            DfcFace::Back => &self.front,
        }
    }

    /// Flips between front and back faces, returning `(previous_face, new_face)`.
    pub fn flip(&mut self) -> (DfcFace, DfcFace) {
        let from = self.current_face;
        let to = from.opposite();
        self.current_face = to;
        self.transform_count = self.transform_count.saturating_add(1);
        (from, to)
    }

    /// Returns the mana value of the transforming DFC (CR 712.8e: always front face's mana value).
    #[must_use]
    pub const fn effective_mana_value(&self) -> i32 {
        self.front.mana_value
    }
}

/// Summary returned by [`transform_permanent`] confirming preserved object state (CR 712.18).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransformOutcome {
    /// Preserved permanent object ID.
    pub object_id: ObjectId,
    /// Face before transforming.
    pub from_face: DfcFace,
    /// Face after transforming.
    pub to_face: DfcFace,
    /// Counters preserved across the transform.
    pub preserved_counters: BTreeMap<CounterKind, u32>,
    /// Attached object IDs preserved across the transform.
    pub preserved_attachments: Vec<ObjectId>,
    /// Tapped/untapped orientation preserved across the transform.
    pub preserved_tapped_state: TapState,
}

/// Transforms a permanent in-place between its front and back faces (CR 712.18).
///
/// Preserves `object_id`, `controller`, `owner`, `counters`, `tapped_state`, `marked_damage`,
/// and `attachments`, while updating `card_def_id`, `power`, `toughness`, and `is_creature`
/// from the newly active face.
pub fn transform_permanent(
    permanent: &mut PermanentState,
    dfc: &mut DfcState,
    attachments: &[ObjectId],
) -> TransformOutcome {
    let (from_face, to_face) = dfc.flip();
    let new_face = dfc.active_face();
    permanent.card_def_id = new_face.card_def_id.clone();
    permanent.power = new_face.power;
    permanent.toughness = new_face.toughness;
    permanent.is_creature = new_face.is_creature;

    TransformOutcome {
        object_id: permanent.object_id,
        from_face,
        to_face,
        preserved_counters: permanent.counters.clone(),
        preserved_attachments: attachments.to_vec(),
        preserved_tapped_state: permanent.tapped_state,
    }
}

/// Hard cap on stacked Mutate components preventing unbounded growth.
pub const MAX_MUTATE_STACK_DEPTH: usize = 32;

/// CR 707.2 copiable-value snapshot of a permanent or spell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopiableValues {
    /// Backing card definition ID.
    pub card_def_id: CardDefId,
    /// Display name.
    pub name: String,
    /// Mana value of the copiable object.
    pub mana_value: u32,
    /// Card types and subtypes.
    pub types: Vec<String>,
    /// Copiable power (creatures/vehicles).
    pub power: i32,
    /// Copiable toughness (creatures/vehicles).
    pub toughness: i32,
    /// Copiable keywords.
    pub keywords: BTreeSet<String>,
    /// Copiable rules text/ability identifiers.
    pub abilities: Vec<String>,
}

/// Kind of CR 707 copy/merge effect applied to an object or spell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopyEffectKind {
    /// Standard Clone replacement replacing all copiable values.
    Clone,
    /// CR 729 Mutate merge placing a creature component either on top or underneath.
    Mutate { on_top: bool },
    /// CR 707.10 spell copy preserving chosen targets unless redirected.
    SpellCopy {
        copy_id: ObjectId,
        keep_targets: bool,
        chosen_targets: Vec<ObjectId>,
    },
}

/// Applies a CR 707 copy effect to `base`, returning the resulting copiable values.
#[must_use]
pub fn apply_copy_effect(
    base: &CopiableValues,
    copy_source: &CopiableValues,
    kind: &CopyEffectKind,
) -> CopiableValues {
    match kind {
        CopyEffectKind::Clone => copy_source.clone(),
        CopyEffectKind::Mutate { on_top } => {
            let mut merged = if *on_top {
                copy_source.clone()
            } else {
                base.clone()
            };
            let other = if *on_top { base } else { copy_source };
            for kw in &other.keywords {
                let _ = merged.keywords.insert(kw.clone());
            }
            for ab in &other.abilities {
                if !merged.abilities.contains(ab) {
                    merged.abilities.push(ab.clone());
                }
            }
            merged
        }
        CopyEffectKind::SpellCopy { .. } => base.clone(),
    }
}

/// Builds a CR 707.10 spell-copy record preserving the original chosen targets.
#[must_use]
pub fn copy_spell_preserving_targets(
    original_targets: &[ObjectId],
    copy_id: ObjectId,
) -> CopyEffectKind {
    CopyEffectKind::SpellCopy {
        copy_id,
        keep_targets: true,
        chosen_targets: original_targets.to_vec(),
    }
}

/// Ordered CR 729 Mutate merged permanent pile (index 0 = top component).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutateStack {
    components: Vec<CopiableValues>,
}

impl MutateStack {
    /// Initializes a single-component permanent pile.
    #[must_use]
    pub fn new(base: CopiableValues) -> Self {
        Self {
            components: vec![base],
        }
    }

    /// Number of merged components currently in the pile.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.components.len()
    }

    /// Merges `incoming` either on top or underneath the pile (bounded at `MAX_MUTATE_STACK_DEPTH`).
    pub fn push_mutate(&mut self, incoming: CopiableValues, on_top: bool) -> bool {
        if self.components.len() >= MAX_MUTATE_STACK_DEPTH {
            return false;
        }
        if on_top {
            self.components.insert(0, incoming);
        } else {
            self.components.push(incoming);
        }
        true
    }

    /// Computes effective CR 729.2a copiable characteristics: top component defines name,
    /// mana value, types, and P/T while inheriting all keywords and abilities beneath it.
    #[must_use]
    pub fn effective_copiable_values(&self) -> Option<CopiableValues> {
        let mut out = self.components.first()?.clone();
        for under in self.components.iter().skip(1) {
            for kw in &under.keywords {
                let _ = out.keywords.insert(kw.clone());
            }
            for ab in &under.abilities {
                if !out.abilities.contains(ab) {
                    out.abilities.push(ab.clone());
                }
            }
        }
        Some(out)
    }
}

/// Face-down entry mechanics under CR 708 (including Murders at Karlov Manor Disguise/Cloak).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceDownKind {
    /// Morph (2/2 colorless creature, no ward).
    Morph,
    /// Manifest (2/2 colorless creature, no ward).
    Manifest,
    /// Disguise (2/2 colorless creature with Ward {2}).
    Disguise,
    /// Cloak (2/2 colorless creature with Ward {2}).
    Cloak,
}

impl FaceDownKind {
    /// Returns `true` for face-down mechanics that grant Ward `{2}` (Disguise and Cloak).
    #[must_use]
    pub const fn grants_ward_two(self) -> bool {
        matches!(self, Self::Disguise | Self::Cloak)
    }

    /// Standard face-down creature base power and toughness (`2/2`).
    #[must_use]
    pub const fn base_power_toughness(self) -> (i32, i32) {
        (2, 2)
    }
}

/// Tracks a permanent's CR 708 face-down state and hidden face-up characteristics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceDownState {
    /// Entry mechanic governing ward and turn-face-up rules.
    pub kind: FaceDownKind,
    /// `true` while currently face-down on the battlefield.
    pub is_face_down: bool,
    /// True face-up copiable characteristics revealed when turned face up.
    pub face_up_values: CopiableValues,
    /// Optional special-action cost string to turn face up (e.g. `"{2}{U}"`).
    pub turn_face_up_cost: Option<String>,
}

impl FaceDownState {
    /// Creates a new face-down permanent state.
    #[must_use]
    pub const fn new(
        kind: FaceDownKind,
        face_up_values: CopiableValues,
        turn_face_up_cost: Option<String>,
    ) -> Self {
        Self {
            kind,
            is_face_down: true,
            face_up_values,
            turn_face_up_cost,
        }
    }

    /// Returns effective `(power, toughness)` respecting face-down `2/2` override.
    #[must_use]
    pub const fn effective_power_toughness(&self) -> (i32, i32) {
        if self.is_face_down {
            self.kind.base_power_toughness()
        } else {
            (self.face_up_values.power, self.face_up_values.toughness)
        }
    }

    /// Returns `true` iff this permanent currently has Ward `{2}` from Disguise or Cloak.
    #[must_use]
    pub const fn has_ward_two(&self) -> bool {
        self.is_face_down && self.kind.grants_ward_two()
    }

    /// Turns this permanent face up as a special action (CR 708.7), returning `true` if changed.
    pub fn turn_face_up(&mut self) -> bool {
        if !self.is_face_down {
            return false;
        }
        self.is_face_down = false;
        true
    }
}

/// Multi-face card layout categories (Split CR 709, Adventure CR 715, Room CR 709.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MultiFaceCardKind {
    /// Split card (left or right half, or both when fused).
    Split,
    /// Adventure card (creature main face vs Adventure instant/sorcery).
    Adventure,
    /// Room enchantment (two independently unlockable halves).
    Room,
}

/// Active side selection for a Split, Adventure, or Room card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardSideSelection {
    Left,
    Right,
    Fused,
    CreatureMain,
    AdventureSpell,
    BothRoomsUnlocked,
}

/// Tracks side selection and unlock state for Split, Adventure, and Room cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultiFaceState {
    pub kind: MultiFaceCardKind,
    pub left_label: String,
    pub right_label: String,
    pub selected: CardSideSelection,
    pub unlocked_left: bool,
    pub unlocked_right: bool,
    pub on_adventure_exile: bool,
}

impl MultiFaceState {
    /// Creates a Split card state defaulting to its left half.
    #[must_use]
    pub fn new_split(left_label: impl Into<String>, right_label: impl Into<String>) -> Self {
        Self {
            kind: MultiFaceCardKind::Split,
            left_label: left_label.into(),
            right_label: right_label.into(),
            selected: CardSideSelection::Left,
            unlocked_left: false,
            unlocked_right: false,
            on_adventure_exile: false,
        }
    }

    /// Creates an Adventure card state defaulting to its creature face.
    #[must_use]
    pub fn new_adventure(
        creature_label: impl Into<String>,
        adventure_label: impl Into<String>,
    ) -> Self {
        Self {
            kind: MultiFaceCardKind::Adventure,
            left_label: creature_label.into(),
            right_label: adventure_label.into(),
            selected: CardSideSelection::CreatureMain,
            unlocked_left: false,
            unlocked_right: false,
            on_adventure_exile: false,
        }
    }

    /// Creates a Room card state with both doors locked initially.
    #[must_use]
    pub fn new_room(left_door: impl Into<String>, right_door: impl Into<String>) -> Self {
        Self {
            kind: MultiFaceCardKind::Room,
            left_label: left_door.into(),
            right_label: right_door.into(),
            selected: CardSideSelection::Left,
            unlocked_left: false,
            unlocked_right: false,
            on_adventure_exile: false,
        }
    }

    /// Updates the chosen side when compatible with `self.kind`.
    pub fn select_side(&mut self, side: CardSideSelection) -> bool {
        let valid = matches!(
            (self.kind, side),
            (
                MultiFaceCardKind::Split,
                CardSideSelection::Left | CardSideSelection::Right | CardSideSelection::Fused,
            ) | (
                MultiFaceCardKind::Adventure,
                CardSideSelection::CreatureMain | CardSideSelection::AdventureSpell,
            ) | (
                MultiFaceCardKind::Room,
                CardSideSelection::Left
                    | CardSideSelection::Right
                    | CardSideSelection::BothRoomsUnlocked,
            )
        );
        if !valid {
            return false;
        }
        self.selected = side;
        if self.kind == MultiFaceCardKind::Adventure && side == CardSideSelection::AdventureSpell {
            self.on_adventure_exile = true;
        }
        true
    }

    /// Unlocks the left (`true`) or right (`false`) door on a Room enchantment.
    pub fn unlock_room(&mut self, left_door: bool) -> bool {
        if self.kind != MultiFaceCardKind::Room {
            return false;
        }
        if left_door {
            self.unlocked_left = true;
        } else {
            self.unlocked_right = true;
        }
        self.selected = match (self.unlocked_left, self.unlocked_right) {
            (true, true) => CardSideSelection::BothRoomsUnlocked,
            (true, false) => CardSideSelection::Left,
            (false, true) => CardSideSelection::Right,
            (false, false) => CardSideSelection::Left,
        };
        true
    }
}
