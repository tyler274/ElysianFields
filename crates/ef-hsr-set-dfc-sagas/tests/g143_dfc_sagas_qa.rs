//! Regression QA suite for `ef-hsr-set-dfc-sagas` covering DFC face involution,
//! Saga chapter progression and tamper rejection, `EFX` pack completeness, pure-ASCII
//! metadata hygiene, and deterministic exports/showcase.

#![forbid(unsafe_code)]

use ef_hsr_set_dfc_sagas::{
    DfcCardState, DfcFace, DfcSagaBoundsError, MAX_SAGA_FINAL_CHAPTER, MIN_SAGA_CHAPTER,
    SagaProgressState, advance_saga_lore_pure, clamp_saga_final_chapter_pure, efx_dfc_sagas_pack,
    efx_metadata_index, export_precons_moxfield, export_precons_mtga, showcase_hsr_dfc_sagas,
    transform_dfc_face_pure,
};

#[test]
fn dfc_involution_and_saga_lore_clamp_bounds() {
    assert!(DfcFace::Front.is_front());
    assert!(!DfcFace::Front.is_back());
    assert!(DfcFace::Back.is_back());
    assert_eq!(DfcFace::Front.face_index(), 0);
    assert_eq!(DfcFace::Back.face_index(), 1);
    assert_eq!(
        transform_dfc_face_pure(transform_dfc_face_pure(DfcFace::Front)),
        DfcFace::Front
    );
    assert_eq!(
        transform_dfc_face_pure(transform_dfc_face_pure(DfcFace::Back)),
        DfcFace::Back
    );

    let mut card = DfcCardState::new(DfcFace::Front);
    assert!(card.is_parity_consistent(DfcFace::Front));
    assert_eq!(card.toggle_transform(), DfcFace::Back);
    assert!(card.is_parity_consistent(DfcFace::Front));
    assert_eq!(card.toggle_transform(), DfcFace::Front);
    assert!(card.is_parity_consistent(DfcFace::Front));

    assert_eq!(clamp_saga_final_chapter_pure(0), MIN_SAGA_CHAPTER);
    assert_eq!(
        clamp_saga_final_chapter_pure(u8::MAX),
        MAX_SAGA_FINAL_CHAPTER
    );
    assert_eq!(advance_saga_lore_pure(0, 3), (1, false));
    assert_eq!(advance_saga_lore_pure(2, 3), (3, true));
    assert_eq!(advance_saga_lore_pure(5, 3), (3, true));

    assert_eq!(
        SagaProgressState::new(0),
        Err(DfcSagaBoundsError::InvalidFinalChapter { final_chapter: 0 })
    );
    assert_eq!(
        SagaProgressState::new(MAX_SAGA_FINAL_CHAPTER + 1),
        Err(DfcSagaBoundsError::InvalidFinalChapter {
            final_chapter: MAX_SAGA_FINAL_CHAPTER + 1,
        })
    );

    let mut saga = SagaProgressState::new(3).expect("valid saga");
    assert!(saga.is_conserved());
    assert_eq!(saga.advance_chapter(), Ok(1));
    assert_eq!(saga.advance_chapter(), Ok(2));
    assert_eq!(saga.advance_chapter(), Ok(3));
    assert!(saga.sacrificed() && saga.is_conserved());
    assert_eq!(
        saga.advance_chapter(),
        Err(DfcSagaBoundsError::SagaAlreadyCompleted { final_chapter: 3 })
    );

    let mut tampered: SagaProgressState =
        serde_json::from_str(r#"{"lore_counters":5,"final_chapter":3,"sacrificed":false}"#)
            .expect("deserialize tampered saga");
    assert!(!tampered.is_conserved());
    assert_eq!(
        tampered.advance_chapter(),
        Err(DfcSagaBoundsError::LoreExceedsFinalChapter {
            lore_counters: 5,
            final_chapter: 3,
        })
    );
}

#[test]
fn efx_pack_metadata_precons_and_showcase_determinism() {
    let pack = efx_dfc_sagas_pack();
    assert_eq!(pack.cards.len(), 48);
    assert_eq!(pack.precons.len(), 2);
    assert_eq!(pack.encounters.len(), 2);
    assert_eq!(pack.relics.len(), 6);

    let index = efx_metadata_index();
    assert_eq!(index.len(), pack.cards.len());
    for meta in &index {
        assert!(meta.card_id.is_ascii());
        assert!(meta.collector_number.is_ascii());
        assert!(meta.name.is_ascii());
        assert!(meta.color_identity.is_ascii());
        assert!((1..=4).contains(&meta.min_spoiler_book));
    }

    assert_eq!(export_precons_mtga(), export_precons_mtga());
    assert_eq!(export_precons_moxfield(), export_precons_moxfield());

    let s1 = showcase_hsr_dfc_sagas();
    let s2 = showcase_hsr_dfc_sagas();
    assert_eq!(s1, s2);
    assert!(s1.pack_valid);
    assert_eq!(s1.issue_count, 0);
}
