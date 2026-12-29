//! G146.61 E2E tests for `ef-qa-corpus-extended`.
//!
//! Covers fail-closed release scorecard validation, lossless `u128` token-wipe
//! conservation, and deterministic soak/complex-board digests.

#![forbid(unsafe_code)]

use ef_qa_corpus_extended::{
    SoakAxisKind, check_token_wipe_conservation_u128_pure, compute_release_readiness_scorecard,
    run_complex_board_state_qa_suite, run_extended_qa_soak,
};

#[test]
fn extended_qa_scorecard_and_u128_conservation_are_deterministic() {
    let r1 = run_extended_qa_soak(42);
    let r2 = run_extended_qa_soak(42);
    assert_eq!(r1, r2);

    let card = compute_release_readiness_scorecard(&r1);
    assert!(card.ready_for_playtest);
    assert_eq!(card.soak_axes_passed, SoakAxisKind::ALL.len());

    let mut tampered = r1;
    tampered.results[0].checks_run = 0;
    assert!(!compute_release_readiness_scorecard(&tampered).ready_for_playtest);

    let (surv, dest, conserved) = check_token_wipe_conservation_u128_pure(u64::MAX, 5, 2, 3);
    assert!(conserved);
    assert_eq!(dest, 5);
    assert_eq!(surv + dest, u128::from(u64::MAX) + 5);

    let c1 = run_complex_board_state_qa_suite();
    let c2 = run_complex_board_state_qa_suite();
    assert_eq!(c1, c2);
    assert!(c1.all_passed);
}
