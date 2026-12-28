//! MTG Arena-grade interactive library choice and reveal modal engine.
//!
//! Provides deterministic, `wasm32`-clean, strictly seat-redacted modals for:
//! - Scry N and Surveil N (`ScrySurveilModal`)
//! - London Mulligan bottom-N (`MulliganBottomModal`)
//! - Interactive searchable Tutor with CR 701.19b `FailToFind` (`TutorSearchModal`)
//! - Cascade / top-deck reveal strip (`CascadeRevealModal`)

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod cascade;
pub mod commander_library_fow_and_tutor;
pub mod controller;
pub mod digest;
pub mod error;
pub mod mulligan;
pub mod scry_surveil;
pub mod showcase;
pub mod tutor;
pub mod types;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    LibraryCardSlotNode, LibraryClearModalEvent, LibraryCommitButton, LibraryCommitModalEvent,
    LibraryFailToFindButton, LibraryFailToFindEvent, LibraryModalHeaderText, LibraryModalRoot,
    LibraryOpenCascadeEvent, LibraryOpenMulliganEvent, LibraryOpenScryEvent,
    LibraryOpenSurveilEvent, LibraryOpenTutorEvent, LibraryScryTutorBevyPlugin,
    LibraryScryTutorHudState, LibrarySetViewerSeatEvent,
};
pub use cascade::{
    CascadeHitChoice, CascadeOutcome, CascadePhase, CascadeRevealModal, CascadeRevealSeatView,
};
pub use commander_library_fow_and_tutor::{
    CI_B, CI_G, CI_R, CI_U, CI_W, CI_WUBRG_MASK, CommanderTutorChips, CommanderTutorEntry,
    CommanderTutorSearchResult, LibraryFowView, LibraryPartitionItem, LibraryPartitionQueue,
    LibraryQueueError, LibraryQueueKind, PartitionCommitResult, PartitionZone, TutorGemMeta,
    can_view_library_order, project_library_for_viewer, search_commander_tutor,
};
pub use controller::{ActiveLibraryModal, LibraryModalController, ModalViewForSeat};
pub use digest::{fnv1a_64, json_digest};
pub use error::LibraryModalError;
pub use mulligan::{MulliganBottomModal, MulliganBottomOutcome, MulliganBottomSeatView};
pub use scry_surveil::{
    LibraryInspectionKind, ScryDestination, ScrySurveilModal, ScrySurveilOutcome,
    ScrySurveilSeatView,
};
pub use showcase::{
    LibraryScryTutorShowcase, showcase_library_scry_tutor_ux, showcase_library_scry_tutor_ux_json,
};
pub use tutor::{
    TutorCandidateView, TutorDestination, TutorFilterState, TutorOutcome, TutorPredicate,
    TutorRevealPolicy, TutorSearchModal, TutorSearchSeatView, TutorSortOrder,
};
pub use types::{
    CardColor, CardType, LibraryCard, ModalCardSlot, PublicLogEvent, RedactedCard, SeatId,
    Supertype,
};
