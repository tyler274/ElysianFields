//! Regression tests from the ef-hsr-set-dfc-sagas deep audit.

#![forbid(unsafe_code)]

use ef_hsr_set_dfc_sagas::{DfcCardState, DfcFace, DfcSagaBoundsError, SagaProgressState};

#[test]
fn dfc_toggle_transform_preserves_parity_at_u64_max() {
    let raw = format!(r#"{{"face":"back","transform_count":{}}}"#, u64::MAX);
    let mut state: DfcCardState = serde_json::from_str(&raw).expect("deserialize dfc state");
    assert!(state.is_parity_consistent(DfcFace::Front));
    assert_eq!(state.toggle_transform(), DfcFace::Front);
    assert!(state.is_parity_consistent(DfcFace::Front));
}

#[test]
fn saga_advance_chapter_rejects_invalid_deserialized_final_chapter() {
    let mut zero_cap: SagaProgressState =
        serde_json::from_str(r#"{"lore_counters":0,"final_chapter":0,"sacrificed":false}"#)
            .expect("deserialize zero cap");
    assert_eq!(
        zero_cap.advance_chapter(),
        Err(DfcSagaBoundsError::InvalidFinalChapter { final_chapter: 0 })
    );

    let mut huge_cap: SagaProgressState =
        serde_json::from_str(r#"{"lore_counters":0,"final_chapter":255,"sacrificed":false}"#)
            .expect("deserialize huge cap");
    assert_eq!(
        huge_cap.advance_chapter(),
        Err(DfcSagaBoundsError::InvalidFinalChapter { final_chapter: 255 })
    );
}
