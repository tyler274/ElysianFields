#![forbid(unsafe_code)]
//! G143.62 QA suite for `ef-qa-corpus-extended`: complex board-state torture suite
//! determinism, lossless `u128` token-wipe conservation, Monarch/Goad rules, and
//! fail-closed release readiness scorecard validation.

use ef_qa_corpus_extended::{
    MonarchState, SoakAxisKind, VERIFIED_GAME_CRATES_COUNT, check_token_wipe_conservation_pure,
    check_token_wipe_conservation_u128_pure, compute_release_readiness_scorecard,
    run_complex_board_state_qa_suite, run_extended_qa_soak, transfer_monarch_on_combat_damage,
    validate_goaded_attack_pure,
};

#[test]
fn complex_board_state_suite_is_deterministic_and_lossless_at_u64_max() {
    let r1 = run_complex_board_state_qa_suite();
    let r2 = run_complex_board_state_qa_suite();
    assert_eq!(r1, r2);
    assert!(r1.all_passed);
    assert_eq!(r1.passed_scenarios, r1.total_scenarios);
    assert_eq!(r1.total_scenarios, 5);

    // Lossless u128 conservation with both pools at u64::MAX.
    let (surv_u128, dest_u128, conserved_u128) =
        check_token_wipe_conservation_u128_pure(u64::MAX, u64::MAX, 1_000, u64::MAX);
    assert!(conserved_u128);
    assert_eq!(surv_u128 + dest_u128, (u64::MAX as u128) * 2);

    let (surv_clamped, dest_clamped, conserved_legacy) =
        check_token_wipe_conservation_pure(1_000, 500, 1_200, 100);
    assert!(conserved_legacy);
    assert_eq!(surv_clamped, 400);
    assert_eq!(dest_clamped, 1_100);

    // Monarch crown transfer ignores zero damage or non-monarch defenders.
    let m0 = MonarchState { crown_holder: 0 };
    assert_eq!(
        transfer_monarch_on_combat_damage(m0, 1, 0, 0).crown_holder,
        0
    );
    assert_eq!(
        transfer_monarch_on_combat_damage(m0, 1, 2, 5).crown_holder,
        0
    );
    assert_eq!(
        transfer_monarch_on_combat_damage(m0, 3, 0, 1).crown_holder,
        3
    );

    // Goad forbids self-attack and goader when alternatives exist; allows goader only when alone.
    assert!(!validate_goaded_attack_pure(1, 0, 1, true).legal);
    assert!(!validate_goaded_attack_pure(1, 0, 0, true).legal);
    assert!(validate_goaded_attack_pure(1, 0, 2, true).legal);
    assert!(validate_goaded_attack_pure(1, 0, 0, false).legal);
}

#[test]
fn extended_soak_scorecard_passes_and_fails_closed_on_tampered_reports() {
    let report = run_extended_qa_soak(42);
    assert!(report.all_passed);
    assert_eq!(report.total_violations, 0);

    let card = compute_release_readiness_scorecard(&report);
    assert!(card.ready_for_playtest);
    assert!(card.blocking_issues.is_empty());
    assert_eq!(card.game_crates_count, VERIFIED_GAME_CRATES_COUNT);
    assert_eq!(card.soak_axes_passed, SoakAxisKind::ALL.len());
    assert!((card.overall_score_pct - 100.0).abs() < f64::EPSILON);

    // Zero-check axis fails closed.
    let mut zero_checks = report.clone();
    zero_checks.results[0].checks_run = 0;
    let bad_zero = compute_release_readiness_scorecard(&zero_checks);
    assert!(!bad_zero.ready_for_playtest);
    assert!(!bad_zero.blocking_issues.is_empty());

    // Duplicate axis fails closed.
    let mut dup_axis = report.clone();
    dup_axis.results[1].axis = dup_axis.results[0].axis;
    let bad_dup = compute_release_readiness_scorecard(&dup_axis);
    assert!(!bad_dup.ready_for_playtest);
    assert!(
        bad_dup
            .blocking_issues
            .iter()
            .any(|m| m.contains("duplicate"))
    );

    // Mismatched total_violations fails closed.
    let mut bad_viol = report;
    bad_viol.total_violations = 1;
    let bad_v = compute_release_readiness_scorecard(&bad_viol);
    assert!(!bad_v.ready_for_playtest);
    assert!(
        bad_v
            .blocking_issues
            .iter()
            .any(|m| m.contains("total_violations"))
    );
}
