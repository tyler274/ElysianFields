//! G146.51 E2E tests for `ef-hsr-set-dfc-sagas`.
//!
//! Covers DFC transform involution and parity conservation, Saga chapter
//! monotonicity/completion bounds, and deterministic pack/showcase output.

#![forbid(unsafe_code)]

use ef_hsr_set_dfc_sagas::{
    DfcCardState, DfcFace, DfcSagaBoundsError, MAX_SAGA_FINAL_CHAPTER, SagaProgressState,
    advance_saga_lore_pure, clamp_saga_final_chapter_pure, efx_dfc_sagas_pack,
    showcase_hsr_dfc_sagas, transform_dfc_face_pure,
};

#[test]
fn dfc_transform_involution_and_saga_chapter_transitions_are_conserved() {
    let mut state = DfcCardState::new(DfcFace::Front);
    for step in 1..=8u64 {
        let next = state.toggle_transform();
        assert_eq!(state.transform_count(), step);
        assert!(state.is_parity_consistent(DfcFace::Front));
        assert_eq!(
            next,
            if step % 2 == 1 {
                DfcFace::Back
            } else {
                DfcFace::Front
            }
        );
        assert_eq!(transform_dfc_face_pure(transform_dfc_face_pure(next)), next);
    }

    assert_eq!(clamp_saga_final_chapter_pure(0), 1);
    assert_eq!(
        clamp_saga_final_chapter_pure(u8::MAX),
        MAX_SAGA_FINAL_CHAPTER
    );
    assert_eq!(advance_saga_lore_pure(0, 4), (1, false));
    assert_eq!(advance_saga_lore_pure(3, 4), (4, true));
    assert_eq!(advance_saga_lore_pure(20, 4), (4, true));

    let mut saga = SagaProgressState::new(4).expect("valid 4-chapter saga");
    for expected in 1..=4u8 {
        assert_eq!(saga.advance_chapter(), Ok(expected));
        assert!(saga.is_conserved());
    }
    assert!(saga.sacrificed());
    assert_eq!(
        saga.advance_chapter(),
        Err(DfcSagaBoundsError::SagaAlreadyCompleted { final_chapter: 4 })
    );

    let pack = efx_dfc_sagas_pack();
    assert!(!pack.cards.is_empty());
    assert_eq!(showcase_hsr_dfc_sagas(), showcase_hsr_dfc_sagas());
}
