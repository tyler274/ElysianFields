//! Top-level modal controller coordinating Scry, Surveil, Mulligan, Tutor, and Cascade modals.

use serde::{Deserialize, Serialize};

use crate::cascade::{CascadeHitChoice, CascadeOutcome, CascadeRevealModal, CascadeRevealSeatView};
use crate::digest::json_digest;
use crate::error::LibraryModalError;
use crate::mulligan::{MulliganBottomModal, MulliganBottomOutcome, MulliganBottomSeatView};
use crate::scry_surveil::{ScrySurveilModal, ScrySurveilOutcome, ScrySurveilSeatView};
use crate::tutor::{
    TutorDestination, TutorOutcome, TutorPredicate, TutorSearchModal, TutorSearchSeatView,
};
use crate::types::{LibraryCard, PublicLogEvent, SeatId};

/// Currently active library interaction modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "modal_kind", rename_all = "snake_case")]
pub enum ActiveLibraryModal {
    ScrySurveil(ScrySurveilModal),
    MulliganBottom(MulliganBottomModal),
    TutorSearch(TutorSearchModal),
    CascadeReveal(CascadeRevealModal),
}

/// Strictly redacted seat projection of the currently active modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "modal_kind", rename_all = "snake_case")]
pub enum ModalViewForSeat {
    ScrySurveil(ScrySurveilSeatView),
    MulliganBottom(MulliganBottomSeatView),
    TutorSearch(TutorSearchSeatView),
    CascadeReveal(CascadeRevealSeatView),
}

/// Stateful controller hosting one active library choice/reveal modal and a public opponent log.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryModalController {
    active_modal: Option<ActiveLibraryModal>,
    public_log: Vec<PublicLogEvent>,
}

impl LibraryModalController {
    /// Creates an idle controller with no active modal and an empty public log.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns true if a modal is currently open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.active_modal.is_some()
    }

    /// Borrows the active modal, if any.
    #[must_use]
    pub fn active_modal(&self) -> Option<&ActiveLibraryModal> {
        self.active_modal.as_ref()
    }

    /// Mutably borrows the active modal, if any.
    pub fn active_modal_mut(&mut self) -> Option<&mut ActiveLibraryModal> {
        self.active_modal.as_mut()
    }

    /// Public redacted event log recorded across committed modals.
    #[must_use]
    pub fn public_log(&self) -> &[PublicLogEvent] {
        &self.public_log
    }

    /// Opens a Scry N modal.
    pub fn open_scry(
        &mut self,
        owner_seat: SeatId,
        source_effect: impl Into<String>,
        top_cards: Vec<LibraryCard>,
    ) -> Result<(), LibraryModalError> {
        let modal = ScrySurveilModal::new_scry(owner_seat, source_effect, top_cards)?;
        self.active_modal = Some(ActiveLibraryModal::ScrySurveil(modal));
        Ok(())
    }

    /// Opens a Surveil N modal.
    pub fn open_surveil(
        &mut self,
        owner_seat: SeatId,
        source_effect: impl Into<String>,
        top_cards: Vec<LibraryCard>,
    ) -> Result<(), LibraryModalError> {
        let modal = ScrySurveilModal::new_surveil(owner_seat, source_effect, top_cards)?;
        self.active_modal = Some(ActiveLibraryModal::ScrySurveil(modal));
        Ok(())
    }

    /// Opens a London Mulligan bottom-N modal.
    pub fn open_mulligan_bottom(
        &mut self,
        owner_seat: SeatId,
        opening_hand: Vec<LibraryCard>,
        mulligan_count: usize,
    ) -> Result<(), LibraryModalError> {
        let modal = MulliganBottomModal::new(owner_seat, opening_hand, mulligan_count)?;
        self.active_modal = Some(ActiveLibraryModal::MulliganBottom(modal));
        Ok(())
    }

    /// Opens a searchable Tutor modal.
    pub fn open_tutor(
        &mut self,
        owner_seat: SeatId,
        source_effect: impl Into<String>,
        library_cards: Vec<LibraryCard>,
        predicate: TutorPredicate,
        destination: TutorDestination,
        reveal_to_opponents: bool,
    ) -> Result<(), LibraryModalError> {
        let modal = TutorSearchModal::new(
            owner_seat,
            source_effect,
            library_cards,
            predicate,
            destination,
            reveal_to_opponents,
        )?;
        self.active_modal = Some(ActiveLibraryModal::TutorSearch(modal));
        Ok(())
    }

    /// Opens a Cascade / top-deck reveal strip modal.
    pub fn open_cascade(
        &mut self,
        owner_seat: SeatId,
        source_spell_name: impl Into<String>,
        cascade_mv: u8,
        library_top_down: Vec<LibraryCard>,
        shuffle_seed: u64,
    ) -> Result<(), LibraryModalError> {
        let modal = CascadeRevealModal::new(
            owner_seat,
            source_spell_name,
            cascade_mv,
            library_top_down,
            shuffle_seed,
        )?;
        self.active_modal = Some(ActiveLibraryModal::CascadeReveal(modal));
        Ok(())
    }

    /// Projects the currently active modal for `viewer_seat` with strict opponent redaction.
    #[must_use]
    pub fn view_for_seat(&self, viewer_seat: SeatId) -> Option<ModalViewForSeat> {
        self.active_modal.as_ref().map(|modal| match modal {
            ActiveLibraryModal::ScrySurveil(m) => {
                ModalViewForSeat::ScrySurveil(m.view_for_seat(viewer_seat))
            }
            ActiveLibraryModal::MulliganBottom(m) => {
                ModalViewForSeat::MulliganBottom(m.view_for_seat(viewer_seat))
            }
            ActiveLibraryModal::TutorSearch(m) => {
                ModalViewForSeat::TutorSearch(m.view_for_seat(viewer_seat))
            }
            ActiveLibraryModal::CascadeReveal(m) => {
                ModalViewForSeat::CascadeReveal(m.view_for_seat(viewer_seat))
            }
        })
    }

    /// Mutable access to an active Scry/Surveil modal.
    pub fn scry_surveil_mut(&mut self) -> Result<&mut ScrySurveilModal, LibraryModalError> {
        match self.active_modal.as_mut() {
            Some(ActiveLibraryModal::ScrySurveil(m)) => Ok(m),
            _ => Err(LibraryModalError::NoMatchingModal {
                expected: "scry_surveil",
            }),
        }
    }

    /// Mutable access to an active Mulligan modal.
    pub fn mulligan_mut(&mut self) -> Result<&mut MulliganBottomModal, LibraryModalError> {
        match self.active_modal.as_mut() {
            Some(ActiveLibraryModal::MulliganBottom(m)) => Ok(m),
            _ => Err(LibraryModalError::NoMatchingModal {
                expected: "mulligan_bottom",
            }),
        }
    }

    /// Mutable access to an active Tutor modal.
    pub fn tutor_mut(&mut self) -> Result<&mut TutorSearchModal, LibraryModalError> {
        match self.active_modal.as_mut() {
            Some(ActiveLibraryModal::TutorSearch(m)) => Ok(m),
            _ => Err(LibraryModalError::NoMatchingModal {
                expected: "tutor_search",
            }),
        }
    }

    /// Mutable access to an active Cascade modal.
    pub fn cascade_mut(&mut self) -> Result<&mut CascadeRevealModal, LibraryModalError> {
        match self.active_modal.as_mut() {
            Some(ActiveLibraryModal::CascadeReveal(m)) => Ok(m),
            _ => Err(LibraryModalError::NoMatchingModal {
                expected: "cascade_reveal",
            }),
        }
    }

    /// Commits an active Scry/Surveil modal, appending its public log entry atomically.
    pub fn commit_scry_surveil(&mut self) -> Result<ScrySurveilOutcome, LibraryModalError> {
        let outcome = match self.active_modal.as_ref() {
            Some(ActiveLibraryModal::ScrySurveil(m)) => m.commit()?,
            _ => {
                return Err(LibraryModalError::NoMatchingModal {
                    expected: "scry_surveil",
                });
            }
        };
        self.public_log.push(outcome.public_log.clone());
        self.active_modal = None;
        Ok(outcome)
    }

    /// Commits an active London Mulligan bottom-N modal atomically.
    pub fn commit_mulligan_bottom(&mut self) -> Result<MulliganBottomOutcome, LibraryModalError> {
        let outcome = match self.active_modal.as_ref() {
            Some(ActiveLibraryModal::MulliganBottom(m)) => m.commit()?,
            _ => {
                return Err(LibraryModalError::NoMatchingModal {
                    expected: "mulligan_bottom",
                });
            }
        };
        self.public_log.push(outcome.public_log.clone());
        self.active_modal = None;
        Ok(outcome)
    }

    /// Commits selected card(s) in an active Tutor modal atomically.
    pub fn commit_tutor_pick(&mut self) -> Result<TutorOutcome, LibraryModalError> {
        let outcome = match self.active_modal.as_ref() {
            Some(ActiveLibraryModal::TutorSearch(m)) => m.commit_pick()?,
            _ => {
                return Err(LibraryModalError::NoMatchingModal {
                    expected: "tutor_search",
                });
            }
        };
        self.public_log.push(outcome.public_log.clone());
        self.active_modal = None;
        Ok(outcome)
    }

    /// Commits CR 701.19b FailToFind in an active Tutor modal atomically.
    pub fn commit_tutor_fail_to_find(&mut self) -> Result<TutorOutcome, LibraryModalError> {
        let outcome = match self.active_modal.as_ref() {
            Some(ActiveLibraryModal::TutorSearch(m)) => m.commit_fail_to_find()?,
            _ => {
                return Err(LibraryModalError::NoMatchingModal {
                    expected: "tutor_search",
                });
            }
        };
        self.public_log.push(outcome.public_log.clone());
        self.active_modal = None;
        Ok(outcome)
    }

    /// Resolves an active Cascade modal atomically.
    pub fn resolve_cascade(
        &mut self,
        choice: CascadeHitChoice,
    ) -> Result<CascadeOutcome, LibraryModalError> {
        let outcome = match self.active_modal.as_mut() {
            Some(ActiveLibraryModal::CascadeReveal(m)) => m.resolve(choice)?,
            _ => {
                return Err(LibraryModalError::NoMatchingModal {
                    expected: "cascade_reveal",
                });
            }
        };
        self.public_log.push(outcome.public_log.clone());
        self.active_modal = None;
        Ok(outcome)
    }

    /// Closes any active modal without committing.
    pub fn clear(&mut self) {
        self.active_modal = None;
    }

    /// Computes a deterministic FNV-1a 64-bit digest of the controller state.
    #[must_use]
    pub fn state_digest(&self) -> String {
        json_digest(self)
    }
}
