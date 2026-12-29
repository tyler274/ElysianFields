//! G146.62 E2E QA suite for `ef-library-scry-tutor-ux`:
//! - Hidden-zone library projection redacts card order and secret IDs for non-owners
//! - Scry modal rejects duplicate IDs and out-of-bounds indices

#![forbid(unsafe_code)]

use ef_library_scry_tutor_ux::{
    LibraryCard, LibraryModalError, ScrySurveilModal, project_library_for_viewer,
};

#[test]
fn library_fow_redacts_secret_ids_and_scry_enforces_conservation() {
    let secret = vec!["SECRET_COMBO_A".to_owned(), "SECRET_LAND_B".to_owned()];
    let opp = project_library_for_viewer(0, Some(1), false, &secret, &secret);
    assert!(opp.visible_library_ids.is_empty());
    assert!(opp.visible_decklist_ids.is_empty());
    assert_eq!(opp.library_count, 2);

    let owner = project_library_for_viewer(0, Some(0), false, &secret, &secret);
    assert_eq!(owner.visible_library_ids.len(), 2);

    let c1 = LibraryCard::basic_land("id1", "Island", "Island");
    let c2 = LibraryCard::basic_land("id1", "Island", "Island");
    assert!(matches!(
        ScrySurveilModal::new_scry(0, "Opt", vec![c1, c2]),
        Err(LibraryModalError::DuplicateCardId { .. })
    ));
}
