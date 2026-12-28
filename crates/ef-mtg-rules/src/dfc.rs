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
