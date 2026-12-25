//! Double-faced cards: modal DFC face selection and transforming DFCs (CR 712).

use ef_mtg_rules::{CardDefId, ObjectId};
use serde::{Deserialize, Serialize};

use crate::error::MechanicError;

/// Active physical face of a double-faced card (CR 712.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceKind {
    /// Front face (normal starting face).
    Front,
    /// Back face.
    Back,
}

/// Classification of double-faced card mechanics (CR 712.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DfcKind {
    /// Modal double-faced card: choose which face to cast/play (CR 712.12); cannot transform (CR 712.14a).
    ModalDfc,
    /// Transforming double-faced card: enters front-face up and may transform between faces (CR 712.14).
    TransformingDfc,
}

/// Authoritative face state for a double-faced card instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoubleFacedCardState {
    /// Object identifier of the card or permanent.
    pub object_id: ObjectId,
    /// DFC classification (modal vs transforming).
    pub kind: DfcKind,
    /// Currently active face.
    pub active_face: FaceKind,
    /// Card definition identifier for the front face.
    pub front_def_id: CardDefId,
    /// Card definition identifier for the back face.
    pub back_def_id: CardDefId,
}

impl DoubleFacedCardState {
    /// Returns the card definition identifier of the currently active face.
    #[must_use]
    pub const fn active_def_id(&self) -> &CardDefId {
        match self.active_face {
            FaceKind::Front => &self.front_def_id,
            FaceKind::Back => &self.back_def_id,
        }
    }
}

/// Selects which face of a modal double-faced card is being cast or played (CR 712.12).
pub fn select_mdfc_cast_face(
    state: &mut DoubleFacedCardState,
    face: FaceKind,
) -> Result<CardDefId, MechanicError> {
    if state.kind != DfcKind::ModalDfc {
        return Err(MechanicError::NotModalDfc {
            object_id: state.object_id,
        });
    }
    state.active_face = face;
    Ok(state.active_def_id().clone())
}

/// Transforms a transforming double-faced card between its front and back faces (CR 712.14).
///
/// Rejects modal double-faced cards per CR 712.14a.
pub fn transform_dfc(state: &mut DoubleFacedCardState) -> Result<CardDefId, MechanicError> {
    if state.kind == DfcKind::ModalDfc {
        return Err(MechanicError::CannotTransformModalDfc {
            object_id: state.object_id,
        });
    }
    state.active_face = match state.active_face {
        FaceKind::Front => FaceKind::Back,
        FaceKind::Back => FaceKind::Front,
    };
    Ok(state.active_def_id().clone())
}

/// Canonical transforming double-faced card helper: `Firefly // SAM`.
#[must_use]
pub fn firefly_sam_transforming_dfc(object_id: ObjectId) -> DoubleFacedCardState {
    DoubleFacedCardState {
        object_id,
        kind: DfcKind::TransformingDfc,
        active_face: FaceKind::Front,
        front_def_id: CardDefId::new("hsr_firefly_glamoth_cavalry"),
        back_def_id: CardDefId::new("hsr_sam_complete_combustion"),
    }
}
