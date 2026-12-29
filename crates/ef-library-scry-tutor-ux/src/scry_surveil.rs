//! Scry N and Surveil N interactive modal with explicit top ordering and conservation checks.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::LibraryModalError;
use crate::types::{
    LibraryCard, ModalCardSlot, PublicLogEvent, RedactedCard, SeatId, ensure_unique_card_ids,
    move_index,
};

/// Distinguishes Scry (BottomOfLibrary) from Surveil (Graveyard).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryInspectionKind {
    Scry,
    Surveil,
}

impl LibraryInspectionKind {
    /// Destination zone for cards moved off the top of the library.
    #[must_use]
    pub const fn secondary_destination(self) -> ScryDestination {
        match self {
            Self::Scry => ScryDestination::BottomOfLibrary,
            Self::Surveil => ScryDestination::Graveyard,
        }
    }

    #[must_use]
    const fn past_verb(self) -> &'static str {
        match self {
            Self::Scry => "scried",
            Self::Surveil => "surveilled",
        }
    }

    #[must_use]
    const fn secondary_phrase(self) -> &'static str {
        match self {
            Self::Scry => "on bottom",
            Self::Surveil => "in graveyard",
        }
    }
}

/// Destination lane within a Scry or Surveil modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScryDestination {
    TopOfLibrary,
    BottomOfLibrary,
    Graveyard,
}

/// Outcome returned when committing a [`ScrySurveilModal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScrySurveilOutcome {
    pub owner_seat: SeatId,
    pub kind: LibraryInspectionKind,
    pub top_cards: Vec<LibraryCard>,
    pub bottom_or_graveyard_cards: Vec<LibraryCard>,
    pub secondary_destination: ScryDestination,
    pub public_log: PublicLogEvent,
}

/// Seat-redacted view of a [`ScrySurveilModal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScrySurveilSeatView {
    pub owner_seat: SeatId,
    pub viewer_seat: SeatId,
    pub is_owner: bool,
    pub kind: LibraryInspectionKind,
    pub source_effect: String,
    pub total_count: usize,
    pub top_count: usize,
    pub secondary_count: usize,
    pub secondary_destination: ScryDestination,
    pub top_slots: Vec<ModalCardSlot>,
    pub secondary_slots: Vec<ModalCardSlot>,
}

/// Interactive Scry N / Surveil N modal.
///
/// Cards start on `TopOfLibrary` in their original top-down order. Players can
/// drag/move any card between `TopOfLibrary` and `BottomOfLibrary` (Scry) or
/// `Graveyard` (Surveil), and explicitly reorder cards with up/down or index moves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScrySurveilModal {
    pub owner_seat: SeatId,
    pub kind: LibraryInspectionKind,
    pub source_effect: String,
    original_cards: Vec<LibraryCard>,
    top_order: Vec<String>,
    secondary_order: Vec<String>,
}

impl ScrySurveilModal {
    /// Creates a new Scry N modal over `top_cards` (index 0 = top of library).
    pub fn new_scry(
        owner_seat: SeatId,
        source_effect: impl Into<String>,
        top_cards: Vec<LibraryCard>,
    ) -> Result<Self, LibraryModalError> {
        Self::new(
            owner_seat,
            LibraryInspectionKind::Scry,
            source_effect,
            top_cards,
        )
    }

    /// Creates a new Surveil N modal over `top_cards` (index 0 = top of library).
    pub fn new_surveil(
        owner_seat: SeatId,
        source_effect: impl Into<String>,
        top_cards: Vec<LibraryCard>,
    ) -> Result<Self, LibraryModalError> {
        Self::new(
            owner_seat,
            LibraryInspectionKind::Surveil,
            source_effect,
            top_cards,
        )
    }

    /// Creates a new Scry or Surveil modal.
    pub fn new(
        owner_seat: SeatId,
        kind: LibraryInspectionKind,
        source_effect: impl Into<String>,
        top_cards: Vec<LibraryCard>,
    ) -> Result<Self, LibraryModalError> {
        ensure_unique_card_ids(&top_cards)?;
        let top_order = top_cards.iter().map(|c| c.card_id.clone()).collect();
        Ok(Self {
            owner_seat,
            kind,
            source_effect: source_effect.into(),
            original_cards: top_cards,
            top_order,
            secondary_order: Vec::new(),
        })
    }

    /// Card IDs currently assigned to the top of the library (top-to-bottom).
    #[must_use]
    pub fn top_order(&self) -> &[String] {
        &self.top_order
    }

    /// Card IDs currently assigned to bottom (Scry) or graveyard (Surveil).
    #[must_use]
    pub fn secondary_order(&self) -> &[String] {
        &self.secondary_order
    }

    /// Total number of inspected cards.
    #[must_use]
    pub fn total_count(&self) -> usize {
        self.original_cards.len()
    }

    /// Moves `card_id` to `TopOfLibrary`, optionally at `target_index`.
    pub fn move_to_top(
        &mut self,
        card_id: &str,
        target_index: Option<usize>,
    ) -> Result<(), LibraryModalError> {
        self.ensure_known_card(card_id)?;
        let already_in_top = self.top_order.iter().any(|id| id == card_id);
        let post_len = self.top_order.len() - usize::from(already_in_top);
        let idx = target_index.unwrap_or(post_len);
        if idx > post_len {
            return Err(LibraryModalError::IndexOutOfBounds {
                index: idx,
                len: post_len + 1,
            });
        }
        self.remove_from_lanes(card_id);
        self.top_order.insert(idx, card_id.to_owned());
        Ok(())
    }

    /// Moves `card_id` to `BottomOfLibrary` (for Scry) or `Graveyard` (for Surveil).
    pub fn move_to_secondary(
        &mut self,
        card_id: &str,
        target_index: Option<usize>,
    ) -> Result<(), LibraryModalError> {
        self.ensure_known_card(card_id)?;
        let already_in_secondary = self.secondary_order.iter().any(|id| id == card_id);
        let post_len = self.secondary_order.len() - usize::from(already_in_secondary);
        let idx = target_index.unwrap_or(post_len);
        if idx > post_len {
            return Err(LibraryModalError::IndexOutOfBounds {
                index: idx,
                len: post_len + 1,
            });
        }
        self.remove_from_lanes(card_id);
        self.secondary_order.insert(idx, card_id.to_owned());
        Ok(())
    }

    /// Moves a card currently on top one position closer to the very top (index 0).
    pub fn move_top_up(&mut self, card_id: &str) -> Result<(), LibraryModalError> {
        let pos = self
            .top_order
            .iter()
            .position(|id| id == card_id)
            .ok_or_else(|| LibraryModalError::CardNotFound {
                card_id: card_id.to_owned(),
            })?;
        if pos > 0 {
            self.top_order.swap(pos, pos - 1);
        }
        Ok(())
    }

    /// Moves a card currently on top one position deeper.
    pub fn move_top_down(&mut self, card_id: &str) -> Result<(), LibraryModalError> {
        let pos = self
            .top_order
            .iter()
            .position(|id| id == card_id)
            .ok_or_else(|| LibraryModalError::CardNotFound {
                card_id: card_id.to_owned(),
            })?;
        if pos + 1 < self.top_order.len() {
            self.top_order.swap(pos, pos + 1);
        }
        Ok(())
    }

    /// Reorders cards inside the `TopOfLibrary` lane using drag-and-drop indices.
    pub fn reorder_top(
        &mut self,
        from_index: usize,
        to_index: usize,
    ) -> Result<(), LibraryModalError> {
        move_index(&mut self.top_order, from_index, to_index)
    }

    /// Reorders cards inside the secondary lane (`BottomOfLibrary` or `Graveyard`).
    pub fn reorder_secondary(
        &mut self,
        from_index: usize,
        to_index: usize,
    ) -> Result<(), LibraryModalError> {
        move_index(&mut self.secondary_order, from_index, to_index)
    }

    /// Validates exact card conservation: zero duplicated, dropped, or foreign cards.
    pub fn validate_conservation(&self) -> Result<(), LibraryModalError> {
        let expected: BTreeSet<&str> = self
            .original_cards
            .iter()
            .map(|c| c.card_id.as_str())
            .collect();
        let mut seen = BTreeSet::new();

        for id in self.top_order.iter().chain(self.secondary_order.iter()) {
            if !expected.contains(id.as_str()) {
                return Err(LibraryModalError::ConservationViolation {
                    reason: format!("foreign card `{id}` present in modal lanes"),
                });
            }
            if !seen.insert(id.as_str()) {
                return Err(LibraryModalError::ConservationViolation {
                    reason: format!("duplicate card `{id}` present across modal lanes"),
                });
            }
        }

        if seen.len() != expected.len() {
            let missing: Vec<&str> = expected.difference(&seen).copied().collect();
            return Err(LibraryModalError::ConservationViolation {
                reason: format!("missing card(s): {}", missing.join(", ")),
            });
        }
        Ok(())
    }

    /// Commits the modal decision and returns ordered cards plus a redacted public log entry.
    pub fn commit(&self) -> Result<ScrySurveilOutcome, LibraryModalError> {
        self.validate_conservation()?;
        let lookup: BTreeMap<&str, &LibraryCard> = self
            .original_cards
            .iter()
            .map(|c| (c.card_id.as_str(), c))
            .collect();

        let top_cards: Vec<LibraryCard> = self
            .top_order
            .iter()
            .filter_map(|id| lookup.get(id.as_str()).map(|c| (*c).clone()))
            .collect();
        let bottom_or_graveyard_cards: Vec<LibraryCard> = self
            .secondary_order
            .iter()
            .filter_map(|id| lookup.get(id.as_str()).map(|c| (*c).clone()))
            .collect();

        let message = format!(
            "Seat {} {} {}: kept {} on top, put {} {}",
            self.owner_seat,
            self.kind.past_verb(),
            self.original_cards.len(),
            top_cards.len(),
            bottom_or_graveyard_cards.len(),
            self.kind.secondary_phrase(),
        );

        let action_kind = match self.kind {
            LibraryInspectionKind::Scry => "scry_commit",
            LibraryInspectionKind::Surveil => "surveil_commit",
        };

        Ok(ScrySurveilOutcome {
            owner_seat: self.owner_seat,
            kind: self.kind,
            top_cards,
            bottom_or_graveyard_cards,
            secondary_destination: self.kind.secondary_destination(),
            public_log: PublicLogEvent {
                seat: self.owner_seat,
                action_kind: action_kind.to_owned(),
                message,
            },
        })
    }

    /// Projects this modal for `viewer_seat`.
    ///
    /// Opponents receive only counts and opaque card-back slots - never card names or IDs.
    #[must_use]
    pub fn view_for_seat(&self, viewer_seat: SeatId) -> ScrySurveilSeatView {
        let is_owner = viewer_seat == self.owner_seat;
        let lookup: BTreeMap<&str, &LibraryCard> = self
            .original_cards
            .iter()
            .map(|c| (c.card_id.as_str(), c))
            .collect();

        let top_slots = if is_owner {
            self.top_order
                .iter()
                .filter_map(|id| {
                    lookup.get(id.as_str()).map(|c| ModalCardSlot::Visible {
                        card: Box::new((*c).clone()),
                    })
                })
                .collect()
        } else {
            (0..self.top_order.len())
                .map(|i| ModalCardSlot::Hidden {
                    back: RedactedCard::new(i),
                })
                .collect()
        };

        let secondary_offset = self.top_order.len();
        let secondary_slots = if is_owner {
            self.secondary_order
                .iter()
                .filter_map(|id| {
                    lookup.get(id.as_str()).map(|c| ModalCardSlot::Visible {
                        card: Box::new((*c).clone()),
                    })
                })
                .collect()
        } else {
            (0..self.secondary_order.len())
                .map(|i| ModalCardSlot::Hidden {
                    back: RedactedCard::new(secondary_offset + i),
                })
                .collect()
        };

        ScrySurveilSeatView {
            owner_seat: self.owner_seat,
            viewer_seat,
            is_owner,
            kind: self.kind,
            source_effect: self.source_effect.clone(),
            total_count: self.original_cards.len(),
            top_count: self.top_order.len(),
            secondary_count: self.secondary_order.len(),
            secondary_destination: self.kind.secondary_destination(),
            top_slots,
            secondary_slots,
        }
    }

    fn ensure_known_card(&self, card_id: &str) -> Result<(), LibraryModalError> {
        if self.original_cards.iter().any(|c| c.card_id == card_id) {
            Ok(())
        } else {
            Err(LibraryModalError::CardNotFound {
                card_id: card_id.to_owned(),
            })
        }
    }

    fn remove_from_lanes(&mut self, card_id: &str) {
        self.top_order.retain(|id| id != card_id);
        self.secondary_order.retain(|id| id != card_id);
    }
}
