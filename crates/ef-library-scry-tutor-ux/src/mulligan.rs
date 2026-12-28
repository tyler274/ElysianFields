//! London Mulligan bottom-N interactive modal (CR 103.5).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::LibraryModalError;
use crate::types::{
    LibraryCard, ModalCardSlot, PublicLogEvent, RedactedCard, SeatId, ensure_unique_card_ids,
    move_index,
};

/// Outcome emitted when confirming a [`MulliganBottomModal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MulliganBottomOutcome {
    pub owner_seat: SeatId,
    pub kept_hand: Vec<LibraryCard>,
    /// Cards placed on the bottom of the library in the exact order chosen by the player.
    pub bottom_cards: Vec<LibraryCard>,
    pub public_log: PublicLogEvent,
}

/// Seat-redacted view of a [`MulliganBottomModal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MulliganBottomSeatView {
    pub owner_seat: SeatId,
    pub viewer_seat: SeatId,
    pub is_owner: bool,
    pub hand_size: usize,
    pub required_bottom: usize,
    pub selected_count: usize,
    pub can_confirm: bool,
    pub hand_slots: Vec<ModalCardSlot>,
    /// Selected card IDs in chosen bottom order (empty for non-owner seats).
    pub selected_bottom_ids: Vec<String>,
}

/// Interactive London Mulligan bottom-N modal.
///
/// The player selects exact `mulligan_count` cards from the opening hand to put
/// on the bottom of their library in their chosen order. Confirmation is blocked
/// until `selected_bottom_order.len() == required_bottom`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MulliganBottomModal {
    pub owner_seat: SeatId,
    pub required_bottom: usize,
    opening_hand: Vec<LibraryCard>,
    selected_bottom_order: Vec<String>,
}

impl MulliganBottomModal {
    /// Creates a new London Mulligan modal requiring `mulligan_count` cards on bottom.
    pub fn new(
        owner_seat: SeatId,
        opening_hand: Vec<LibraryCard>,
        mulligan_count: usize,
    ) -> Result<Self, LibraryModalError> {
        ensure_unique_card_ids(&opening_hand)?;
        if mulligan_count > opening_hand.len() {
            return Err(LibraryModalError::InvalidMulliganCount {
                required: mulligan_count,
                hand_size: opening_hand.len(),
            });
        }
        Ok(Self {
            owner_seat,
            required_bottom: mulligan_count,
            opening_hand,
            selected_bottom_order: Vec::new(),
        })
    }

    /// Card IDs currently selected to put on the bottom, in exact chosen order.
    #[must_use]
    pub fn selected_bottom_order(&self) -> &[String] {
        &self.selected_bottom_order
    }

    /// Returns true when the exact required number of cards has been selected.
    #[must_use]
    pub fn can_confirm(&self) -> bool {
        self.selected_bottom_order.len() == self.required_bottom
    }

    /// Number of additional selections still required before confirm is enabled.
    #[must_use]
    pub fn remaining_to_select(&self) -> usize {
        self.required_bottom
            .saturating_sub(self.selected_bottom_order.len())
    }

    /// Toggles selection state of `card_id` for bottom placement.
    pub fn toggle_select(&mut self, card_id: &str) -> Result<bool, LibraryModalError> {
        self.ensure_in_hand(card_id)?;
        if let Some(pos) = self
            .selected_bottom_order
            .iter()
            .position(|id| id == card_id)
        {
            self.selected_bottom_order.remove(pos);
            Ok(false)
        } else {
            self.selected_bottom_order.push(card_id.to_owned());
            Ok(true)
        }
    }

    /// Selects `card_id` to go on the bottom (no-op if already selected).
    pub fn select_for_bottom(&mut self, card_id: &str) -> Result<(), LibraryModalError> {
        self.ensure_in_hand(card_id)?;
        if !self.selected_bottom_order.iter().any(|id| id == card_id) {
            self.selected_bottom_order.push(card_id.to_owned());
        }
        Ok(())
    }

    /// Removes `card_id` from the selected bottom list.
    pub fn deselect(&mut self, card_id: &str) -> Result<(), LibraryModalError> {
        self.ensure_in_hand(card_id)?;
        self.selected_bottom_order.retain(|id| id != card_id);
        Ok(())
    }

    /// Moves a selected bottom card one slot earlier in the bottom ordering.
    pub fn move_selected_up(&mut self, card_id: &str) -> Result<(), LibraryModalError> {
        let pos = self
            .selected_bottom_order
            .iter()
            .position(|id| id == card_id)
            .ok_or_else(|| LibraryModalError::CardNotFound {
                card_id: card_id.to_owned(),
            })?;
        if pos > 0 {
            self.selected_bottom_order.swap(pos, pos - 1);
        }
        Ok(())
    }

    /// Moves a selected bottom card one slot later in the bottom ordering.
    pub fn move_selected_down(&mut self, card_id: &str) -> Result<(), LibraryModalError> {
        let pos = self
            .selected_bottom_order
            .iter()
            .position(|id| id == card_id)
            .ok_or_else(|| LibraryModalError::CardNotFound {
                card_id: card_id.to_owned(),
            })?;
        if pos + 1 < self.selected_bottom_order.len() {
            self.selected_bottom_order.swap(pos, pos + 1);
        }
        Ok(())
    }

    /// Reorders selected bottom cards by index.
    pub fn reorder_selected(
        &mut self,
        from_index: usize,
        to_index: usize,
    ) -> Result<(), LibraryModalError> {
        move_index(&mut self.selected_bottom_order, from_index, to_index)
    }

    /// Confirms the mulligan keep/bottom decision.
    ///
    /// Fails if `selected_bottom_order.len() != required_bottom`.
    pub fn commit(&self) -> Result<MulliganBottomOutcome, LibraryModalError> {
        if self.selected_bottom_order.len() != self.required_bottom {
            return Err(LibraryModalError::MulliganSelectionMismatch {
                required: self.required_bottom,
                selected: self.selected_bottom_order.len(),
            });
        }

        let selected_set: BTreeSet<&str> = self
            .selected_bottom_order
            .iter()
            .map(String::as_str)
            .collect();
        let lookup: BTreeMap<&str, &LibraryCard> = self
            .opening_hand
            .iter()
            .map(|c| (c.card_id.as_str(), c))
            .collect();

        let mut bottom_cards = Vec::with_capacity(self.selected_bottom_order.len());
        let mut seen_bottom = BTreeSet::new();
        for id in &self.selected_bottom_order {
            if !seen_bottom.insert(id.as_str()) {
                return Err(LibraryModalError::DuplicateCardId {
                    card_id: id.clone(),
                });
            }
            let Some(card) = lookup.get(id.as_str()) else {
                return Err(LibraryModalError::CardNotFound {
                    card_id: id.clone(),
                });
            };
            bottom_cards.push((*card).clone());
        }
        let kept_hand: Vec<LibraryCard> = self
            .opening_hand
            .iter()
            .filter(|c| !selected_set.contains(c.card_id.as_str()))
            .cloned()
            .collect();

        if bottom_cards.len() != self.required_bottom
            || kept_hand.len() + bottom_cards.len() != self.opening_hand.len()
        {
            return Err(LibraryModalError::ConservationViolation {
                reason: "mulligan kept + bottom counts did not match opening hand size".to_owned(),
            });
        }

        let message = format!(
            "Seat {} kept {} card(s) and put {} on the bottom",
            self.owner_seat,
            kept_hand.len(),
            bottom_cards.len(),
        );

        Ok(MulliganBottomOutcome {
            owner_seat: self.owner_seat,
            kept_hand,
            bottom_cards,
            public_log: PublicLogEvent {
                seat: self.owner_seat,
                action_kind: "mulligan_bottom_commit".to_owned(),
                message,
            },
        })
    }

    /// Projects this modal for `viewer_seat`.
    ///
    /// Opponents see only counts and opaque card backs - never card identities.
    #[must_use]
    pub fn view_for_seat(&self, viewer_seat: SeatId) -> MulliganBottomSeatView {
        let is_owner = viewer_seat == self.owner_seat;
        let hand_slots = if is_owner {
            self.opening_hand
                .iter()
                .map(|c| ModalCardSlot::Visible {
                    card: Box::new(c.clone()),
                })
                .collect()
        } else {
            (0..self.opening_hand.len())
                .map(|i| ModalCardSlot::Hidden {
                    back: RedactedCard::new(i),
                })
                .collect()
        };

        MulliganBottomSeatView {
            owner_seat: self.owner_seat,
            viewer_seat,
            is_owner,
            hand_size: self.opening_hand.len(),
            required_bottom: self.required_bottom,
            selected_count: self.selected_bottom_order.len(),
            can_confirm: self.can_confirm(),
            hand_slots,
            selected_bottom_ids: if is_owner {
                self.selected_bottom_order.clone()
            } else {
                Vec::new()
            },
        }
    }

    fn ensure_in_hand(&self, card_id: &str) -> Result<(), LibraryModalError> {
        if self.opening_hand.iter().any(|c| c.card_id == card_id) {
            Ok(())
        } else {
            Err(LibraryModalError::CardNotFound {
                card_id: card_id.to_owned(),
            })
        }
    }
}
