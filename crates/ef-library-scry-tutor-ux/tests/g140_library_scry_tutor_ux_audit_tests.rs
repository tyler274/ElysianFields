#![forbid(unsafe_code)]
//! Regression tests for ef-library-scry-tutor-ux audit fixes.

use ef_library_scry_tutor_ux::{
    CascadeHitChoice, CascadeRevealModal, LibraryCard, LibraryModalError, MulliganBottomModal,
    TutorDestination, TutorPredicate, TutorSearchModal,
};

#[test]
fn tutor_commit_pick_enforces_max_picks_on_tampered_state() {
    let lib = vec![
        LibraryCard::basic_land("l1", "Island", "Island"),
        LibraryCard::basic_land("l2", "Plains", "Plains"),
    ];
    let modal = TutorSearchModal::new(
        0,
        "Evolving Wilds",
        lib,
        TutorPredicate::BasicLand,
        TutorDestination::BattlefieldTapped,
        true,
    )
    .expect("tutor");

    let mut val = serde_json::to_value(&modal).expect("serialize");
    val["selected_card_ids"] = serde_json::json!(["l1", "l2"]);
    let tampered: TutorSearchModal = serde_json::from_value(val).expect("deserialize");
    assert_eq!(
        tampered.commit_pick(),
        Err(LibraryModalError::TutorPickLimitExceeded { max_picks: 1 })
    );
}

#[test]
fn mulligan_commit_rejects_foreign_and_duplicate_bottom_ids() {
    let hand = vec![
        LibraryCard::basic_land("h1", "Island", "Island"),
        LibraryCard::basic_land("h2", "Plains", "Plains"),
        LibraryCard::basic_land("h3", "Swamp", "Swamp"),
    ];
    let modal = MulliganBottomModal::new(0, hand, 2).expect("mulligan");

    let mut foreign_val = serde_json::to_value(&modal).expect("serialize");
    foreign_val["selected_bottom_order"] = serde_json::json!(["h1", "foreign"]);
    let foreign: MulliganBottomModal = serde_json::from_value(foreign_val).expect("deserialize");
    assert_eq!(
        foreign.commit(),
        Err(LibraryModalError::CardNotFound {
            card_id: "foreign".to_owned()
        })
    );

    let mut dup_val = serde_json::to_value(&modal).expect("serialize");
    dup_val["selected_bottom_order"] = serde_json::json!(["h1", "h1"]);
    let dup: MulliganBottomModal = serde_json::from_value(dup_val).expect("deserialize");
    assert_eq!(
        dup.commit(),
        Err(LibraryModalError::DuplicateCardId {
            card_id: "h1".to_owned()
        })
    );
}

#[test]
fn cascade_resolve_rejects_missing_hit_card_id_on_cast() {
    let lib = vec![LibraryCard::basic_land("c1", "Mountain", "Mountain")];
    let mut modal = CascadeRevealModal::new(0, "Bloodbraid Elf", 4, lib, 99).expect("cascade");
    let _ = modal.reveal_until_hit().expect("reveal");

    let mut val = serde_json::to_value(&modal).expect("serialize");
    val["hit_card_id"] = serde_json::json!("missing-hit");
    let mut tampered: CascadeRevealModal = serde_json::from_value(val).expect("deserialize");
    assert_eq!(
        tampered.resolve(CascadeHitChoice::CastWithoutPayingManaCost),
        Err(LibraryModalError::NoCascadeHit { cascade_mv: 4 })
    );
}
