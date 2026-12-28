#![forbid(unsafe_code)]
//! G146 gemology catalog ASCII/control/bidi sanitization and permanent learned
//! design preservation E2E suite for `ef-gemology-catalog`.

use std::collections::BTreeSet;

use ef_gemology_catalog::{
    ExtractionDesignState, ExtractionOutcomeKind, IntaglioScoringError,
    merge_learned_designs_append_only, settle_extraction_preserving_designs_pure, to_ascii_display,
    verify_learned_design_permanence_pure,
};

#[test]
fn g146_to_ascii_display_strips_c0_c1_zero_width_and_bidi() {
    let raw = "Diamond\x07\u{0085}\u{200B}Cut\u{202E}\u{FEFF}!";
    let clean = to_ascii_display(raw);
    assert_eq!(clean, "Diamond Cut!");
    assert!(clean.is_ascii());
    assert!(!clean.chars().any(char::is_control));
}

#[test]
fn g146_learned_designs_remain_monotonic_across_failed_extractions() {
    let before: BTreeSet<u64> = [1, 3, 5].into_iter().collect();
    let expanded: BTreeSet<u64> = [1, 3, 5, 8].into_iter().collect();
    let shrunk: BTreeSet<u64> = [1, 5].into_iter().collect();
    assert_eq!(
        merge_learned_designs_append_only(&before, &expanded).expect("append-only ok"),
        expanded
    );
    assert!(matches!(
        merge_learned_designs_append_only(&before, &shrunk),
        Err(IntaglioScoringError::LearnedDesignIdDeletionBlocked { design_id: 3 })
    ));

    let init = ExtractionDesignState {
        learned_design_mask: 0b0011_0101,
        banked_shards: 40,
        pending_extraction_shards: 25,
        forfeited_shards: 0,
    };
    let after_fail =
        settle_extraction_preserving_designs_pure(init, ExtractionOutcomeKind::EliminatedInRaid);
    assert_eq!(after_fail.learned_design_mask, init.learned_design_mask);
    assert_eq!(after_fail.banked_shards, 40);
    assert_eq!(after_fail.pending_extraction_shards, 0);
    assert_eq!(after_fail.forfeited_shards, 25);
    assert!(
        verify_learned_design_permanence_pure(
            init.learned_design_mask,
            after_fail.learned_design_mask
        )
        .is_ok()
    );
    assert!(matches!(
        verify_learned_design_permanence_pure(0b0101, 0b0001),
        Err(IntaglioScoringError::LearnedDesignLossBlocked { lost_bits: 0b0100 })
    ));
}
