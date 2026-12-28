#![forbid(unsafe_code)]
//! Audit QA tests for `ef-hsr-set-dfc-sagas` DFC transform involution/parity,
//! Saga chapter monotonicity, and deterministic showcase output.

use ef_hsr_set_dfc_sagas::{
    DfcCardState, DfcFace, DfcSagaBoundsError, MAX_SAGA_FINAL_CHAPTER, SagaProgressState,
    advance_saga_lore_pure, clamp_saga_final_chapter_pure, efx_dfc_sagas_pack,
    showcase_hsr_dfc_sagas, transform_dfc_face_pure,
};

#[test]
fn dfc_involution_saga_chapters_and_showcase_determinism_hold() {
    assert_eq!(
        transform_dfc_face_pure(transform_dfc_face_pure(DfcFace::Front)),
        DfcFace::Front
    );
    assert_eq!(
        transform_dfc_face_pure(transform_dfc_face_pure(DfcFace::Back)),
        DfcFace::Back
    );

    let mut dfc = DfcCardState::new(DfcFace::Front);
    for _ in 0..5 {
        let _ = dfc.toggle_transform();
        assert!(dfc.is_parity_consistent(DfcFace::Front));
    }

    assert_eq!(clamp_saga_final_chapter_pure(0), 1);
    assert_eq!(
        clamp_saga_final_chapter_pure(u8::MAX),
        MAX_SAGA_FINAL_CHAPTER
    );
    assert_eq!(advance_saga_lore_pure(2, 3), (3, true));
    assert_eq!(advance_saga_lore_pure(99, 3), (3, true));

    assert!(matches!(
        SagaProgressState::new(0),
        Err(DfcSagaBoundsError::InvalidFinalChapter { final_chapter: 0 })
    ));
    assert!(matches!(
        SagaProgressState::new(MAX_SAGA_FINAL_CHAPTER + 1),
        Err(DfcSagaBoundsError::InvalidFinalChapter { .. })
    ));

    let mut saga = SagaProgressState::new(3).expect("valid saga");
    assert_eq!(saga.advance_chapter(), Ok(1));
    assert_eq!(saga.advance_chapter(), Ok(2));
    assert_eq!(saga.advance_chapter(), Ok(3));
    assert!(saga.sacrificed());
    assert!(saga.is_conserved());
    assert_eq!(
        saga.advance_chapter(),
        Err(DfcSagaBoundsError::SagaAlreadyCompleted { final_chapter: 3 })
    );

    let pack = efx_dfc_sagas_pack();
    assert!(!pack.cards.is_empty());
    let s1 = showcase_hsr_dfc_sagas();
    let s2 = showcase_hsr_dfc_sagas();
    assert_eq!(s1, s2);
}
