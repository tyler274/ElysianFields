#![forbid(unsafe_code)]
//! G144.80 QA suite for `ef-library-scry-tutor-ux`.
//!
//! Covers out-of-bounds deck/scry indices, duplicate card ID rejection,
//! Brainstorm exact top-count enforcement, and strict opponent/spectator
//! privacy separation across Scry, Tutor, and Mulligan projections.

use ef_library_scry_tutor_ux::{
    LibraryCard, LibraryModalError, LibraryPartitionQueue, LibraryQueueError, LibraryQueueKind,
    ModalCardSlot, PartitionZone, ScrySurveilModal, TutorDestination, TutorPredicate,
    TutorSearchModal, project_library_for_viewer,
};

#[test]
fn scry_and_partition_enforce_index_bounds_and_exact_conservation() {
    let cards = vec![
        LibraryCard::basic_land("c1", "Island", "Island"),
        LibraryCard::basic_land("c2", "Swamp", "Swamp"),
    ];
    let mut dup_cards = cards.clone();
    dup_cards.push(LibraryCard::basic_land("c1", "Island Copy", "Island"));
    assert!(matches!(
        ScrySurveilModal::new_scry(0, "Opt", dup_cards),
        Err(LibraryModalError::DuplicateCardId { .. })
    ));

    let mut scry = ScrySurveilModal::new_scry(0, "Preordain", cards).expect("scry modal");
    assert!(matches!(
        scry.move_to_top("c1", Some(99)),
        Err(LibraryModalError::IndexOutOfBounds { .. })
    ));
    assert!(matches!(
        scry.reorder_top(0, 5),
        Err(LibraryModalError::IndexOutOfBounds { .. })
    ));
    scry.move_to_secondary("c1", None).expect("move bottom");
    assert!(matches!(
        scry.reorder_secondary(1, 0),
        Err(LibraryModalError::IndexOutOfBounds { .. })
    ));

    // Brainstorm queue fails closed when required_top_count exceeds total cards.
    let mut bs = LibraryPartitionQueue::new(
        LibraryQueueKind::Brainstorm,
        &[("b1", "Ponder"), ("b2", "Brainstorm")],
        Some(3),
    );
    assert!(matches!(
        bs.commit(),
        Err(LibraryQueueError::InvalidBrainstormTopCount {
            expected: 3,
            actual: 2
        })
    ));
    assert!(matches!(
        bs.set_zone("b1", PartitionZone::Graveyard),
        Err(LibraryQueueError::IllegalDestination { .. })
    ));
}

#[test]
fn hidden_library_and_modal_views_never_leak_secret_ids_to_non_owners() {
    let lib = vec![
        LibraryCard::basic_land("SECRET_LAND_1", "Island", "Island"),
        LibraryCard::basic_land("SECRET_LAND_2", "Mountain", "Mountain"),
    ];
    let tutor = TutorSearchModal::new(
        0,
        "Vampiric Tutor",
        lib.clone(),
        TutorPredicate::BasicLand,
        TutorDestination::TopOfLibrary,
        false,
    )
    .expect("tutor");
    let opp_tutor = tutor.view_for_seat(1);
    assert!(!opp_tutor.is_owner);
    assert!(opp_tutor.candidates.is_empty());
    assert!(opp_tutor.selected_card_ids.is_empty());
    assert!(opp_tutor.filter.is_none());

    let scry = ScrySurveilModal::new_scry(0, "Serum Visions", lib).expect("scry");
    let opp_scry = scry.view_for_seat(2);
    assert!(!opp_scry.is_owner);
    assert!(
        opp_scry
            .top_slots
            .iter()
            .all(|slot| matches!(slot, ModalCardSlot::Hidden { .. }))
    );

    let ids = vec!["SECRET_TOP".to_owned(), "SECRET_NEXT".to_owned()];
    let deck = vec!["SECRET_DECK_CARD".to_owned()];
    let opp_fow = project_library_for_viewer(0, Some(3), false, &ids, &deck);
    let spec_fow = project_library_for_viewer(0, None, false, &ids, &deck);
    assert!(!opp_fow.leaks_any_id(&["SECRET_TOP", "SECRET_NEXT", "SECRET_DECK_CARD"]));
    assert!(!spec_fow.leaks_any_id(&["SECRET_TOP", "SECRET_NEXT", "SECRET_DECK_CARD"]));
}
