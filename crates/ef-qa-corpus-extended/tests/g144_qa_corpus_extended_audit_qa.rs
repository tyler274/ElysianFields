#![forbid(unsafe_code)]

//! G144 QA suite verifying fail-closed scorecard validation, lossless `u128`
//! token-wipe conservation, and deterministic complex board-state QA output in
//! `ef-qa-corpus-extended`.

use ef_qa_corpus_extended::{
    SoakAxisKind, check_token_wipe_conservation_u128_pure, compute_release_readiness_scorecard,
    run_complex_board_state_qa_suite, run_extended_qa_soak,
};

#[test]
fn scorecard_fails_closed_on_missing_or_tampered_axes() {
    let report = run_extended_qa_soak(2026_1227);
    let card = compute_release_readiness_scorecard(&report);
    assert!(card.ready_for_playtest);
    assert_eq!(card.soak_axes_passed, SoakAxisKind::ALL.len());
    assert_eq!(card.blocking_issues.len(), 0);

    // Tamper passed_axes mismatch.
    let mut bad_count = report.clone();
    bad_count.passed_axes = bad_count.passed_axes.saturating_sub(1);
    let bad_card = compute_release_readiness_scorecard(&bad_count);
    assert!(!bad_card.ready_for_playtest);
    assert!(!bad_card.blocking_issues.is_empty());

    // Tamper duplicate axis.
    let mut dup_axis = report.clone();
    let first = dup_axis.results[0].clone();
    dup_axis.results[1] = first;
    let dup_card = compute_release_readiness_scorecard(&dup_axis);
    assert!(!dup_card.ready_for_playtest);
    assert!(!dup_card.blocking_issues.is_empty());

    // Tamper zero checks_run.
    let mut zero_checks = report;
    zero_checks.results[0].checks_run = 0;
    let zero_card = compute_release_readiness_scorecard(&zero_checks);
    assert!(!zero_card.ready_for_playtest);
    assert!(!zero_card.blocking_issues.is_empty());
}

#[test]
fn lossless_u128_wipe_conservation_and_complex_board_qa_are_deterministic() {
    let (surv, dest, conserved) =
        check_token_wipe_conservation_u128_pure(u64::MAX, u64::MAX, 10, 20);
    assert!(conserved);
    assert_eq!(dest, 30);
    assert_eq!(surv + dest, u128::from(u64::MAX) * 2);

    let r1 = run_complex_board_state_qa_suite();
    let r2 = run_complex_board_state_qa_suite();
    assert_eq!(r1, r2);
    assert!(r1.all_passed);
    assert_eq!(r1.passed_scenarios, r1.total_scenarios);
}
