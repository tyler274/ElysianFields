use ef_hsr_set_dfc_sagas::{
    DEFAULT_SAGA_FINAL_CHAPTER, DfcCardState, DfcFace, DfcSagaBoundsError, MAX_SAGA_FINAL_CHAPTER,
    MIN_SAGA_CHAPTER, SagaProgressState, advance_saga_lore_pure, clamp_saga_final_chapter_pure,
    transform_dfc_face_pure,
};

#[test]
fn dfc_transform_involution_and_parity_invariants() {
    assert!(DfcFace::Front.is_front());
    assert!(DfcFace::Back.is_back());
    assert_eq!(transform_dfc_face_pure(DfcFace::Front), DfcFace::Back);
    assert_eq!(transform_dfc_face_pure(DfcFace::Back), DfcFace::Front);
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
    assert_eq!(card.transform_count(), 2);
    assert!(card.is_parity_consistent(DfcFace::Front));
}

#[test]
fn saga_chapter_progression_clamping_and_fail_closed_completion() {
    assert_eq!(clamp_saga_final_chapter_pure(0), MIN_SAGA_CHAPTER);
    assert_eq!(clamp_saga_final_chapter_pure(99), MAX_SAGA_FINAL_CHAPTER);
    assert_eq!(advance_saga_lore_pure(0, 3), (1, false));
    assert_eq!(advance_saga_lore_pure(2, 3), (3, true));
    assert_eq!(advance_saga_lore_pure(9, 3), (3, true));

    assert_eq!(
        SagaProgressState::new(0),
        Err(DfcSagaBoundsError::InvalidFinalChapter { final_chapter: 0 })
    );
    assert_eq!(
        SagaProgressState::new(MAX_SAGA_FINAL_CHAPTER + 1),
        Err(DfcSagaBoundsError::InvalidFinalChapter {
            final_chapter: MAX_SAGA_FINAL_CHAPTER + 1
        })
    );

    let mut saga = SagaProgressState::new(DEFAULT_SAGA_FINAL_CHAPTER).expect("valid saga");
    assert!(saga.is_conserved());
    assert_eq!(saga.advance_chapter(), Ok(1));
    assert_eq!(saga.advance_chapter(), Ok(2));
    assert!(!saga.sacrificed());
    assert_eq!(saga.advance_chapter(), Ok(3));
    assert!(saga.sacrificed());
    assert!(saga.is_conserved());
    assert_eq!(
        saga.advance_chapter(),
        Err(DfcSagaBoundsError::SagaAlreadyCompleted {
            final_chapter: DEFAULT_SAGA_FINAL_CHAPTER
        })
    );
}
