#![forbid(unsafe_code)]

//! Additional QA coverage for `ef-qa-corpus-extended`:
//! scorecard fail-closed tampering matrices, Monarch/Goad/token-wipe boundary
//! rules, soak axis uniqueness/serde round-trips, and extreme seed safety.

use std::collections::BTreeSet;

use ef_qa_corpus_extended::{
    ExtendedQaSoakReport, MonarchState, SoakAxisKind, SoakAxisResult, VERIFIED_GAME_CRATES_COUNT,
    check_token_wipe_conservation_pure, compute_release_readiness_scorecard,
    run_complex_board_state_qa_suite, run_extended_qa_soak, transfer_monarch_on_combat_damage,
    validate_goaded_attack_pure,
};

fn synthetic_clean_report() -> ExtendedQaSoakReport {
    let results: Vec<SoakAxisResult> = SoakAxisKind::ALL
        .iter()
        .enumerate()
        .map(|(idx, &axis)| SoakAxisResult {
            axis,
            passed: true,
            checks_run: idx + 1,
            violations: 0,
            detail: format!("ok:{}", axis.as_str()),
            digest: idx as u64 + 1,
        })
        .collect();
    let total_axes = results.len();
    ExtendedQaSoakReport {
        total_axes,
        passed_axes: total_axes,
        total_violations: 0,
        all_passed: true,
        results,
        soak_digest: 0xABCD,
    }
}

#[test]
fn scorecard_fail_closed_matrix_and_overflow_safety() {
    // Baseline synthetic report passes cleanly.
    let base = synthetic_clean_report();
    let base_card = compute_release_readiness_scorecard(&base);
    assert!(base_card.ready_for_playtest);
    assert_eq!(base_card.game_crates_count, VERIFIED_GAME_CRATES_COUNT);
    assert_eq!(base_card.soak_axes_passed, SoakAxisKind::ALL.len());
    assert_eq!(base_card.soak_axes_total, SoakAxisKind::ALL.len());
    assert!((base_card.overall_score_pct - 100.0).abs() < f64::EPSILON);
    assert!(base_card.blocking_issues.is_empty());

    // Duplicate axis replacing another axis fails with missing axis.
    let mut dup_axis = base.clone();
    dup_axis.results[1].axis = dup_axis.results[0].axis;
    let dup_card = compute_release_readiness_scorecard(&dup_axis);
    assert!(!dup_card.ready_for_playtest);
    assert!(
        dup_card
            .blocking_issues
            .iter()
            .any(|msg| msg.contains("missing soak axis"))
    );

    // Extra duplicate axis beyond canonical 11 fails total_axes check.
    let mut extra_axis = base.clone();
    let extra = extra_axis.results[0].clone();
    extra_axis.results.push(extra);
    extra_axis.total_axes = extra_axis.results.len();
    extra_axis.passed_axes = extra_axis.results.len();
    let extra_card = compute_release_readiness_scorecard(&extra_axis);
    assert!(!extra_card.ready_for_playtest);
    assert!(
        extra_card
            .blocking_issues
            .iter()
            .any(|msg| msg.contains("expected 11 canonical soak axes"))
    );

    // Mismatched results.len() vs total_axes fails closed.
    let mut bad_total = base.clone();
    bad_total.total_axes = 10;
    let bad_total_card = compute_release_readiness_scorecard(&bad_total);
    assert!(!bad_total_card.ready_for_playtest);
    assert!(
        bad_total_card
            .blocking_issues
            .iter()
            .any(|msg| msg.contains("does not match results length"))
    );

    // Mismatched passed_axes fails closed.
    let mut bad_passed = base.clone();
    bad_passed.passed_axes = 10;
    let bad_passed_card = compute_release_readiness_scorecard(&bad_passed);
    assert!(!bad_passed_card.ready_for_playtest);
    assert!(
        bad_passed_card
            .blocking_issues
            .iter()
            .any(|msg| msg.contains("reported passed_axes"))
    );

    // Mismatched total_violations fails closed.
    let mut bad_viol = base.clone();
    bad_viol.total_violations = 4;
    let bad_viol_card = compute_release_readiness_scorecard(&bad_viol);
    assert!(!bad_viol_card.ready_for_playtest);
    assert!(
        bad_viol_card
            .blocking_issues
            .iter()
            .any(|msg| msg.contains("reported total_violations"))
    );

    // all_passed=false alone fails closed.
    let mut flag_false = base.clone();
    flag_false.all_passed = false;
    let flag_false_card = compute_release_readiness_scorecard(&flag_false);
    assert!(!flag_false_card.ready_for_playtest);
    assert!(
        flag_false_card
            .blocking_issues
            .iter()
            .any(|msg| msg.contains("all_passed is false"))
    );

    // Saturating violation summation handles usize::MAX without overflowing.
    let mut huge_viol = base;
    huge_viol.results[0].violations = usize::MAX;
    huge_viol.results[1].violations = usize::MAX;
    huge_viol.total_violations = usize::MAX;
    let huge_card = compute_release_readiness_scorecard(&huge_viol);
    assert!(!huge_card.ready_for_playtest);
    assert_eq!(huge_card.soak_axes_passed, SoakAxisKind::ALL.len() - 2);
}

#[test]
fn token_wipe_monarch_and_goad_boundary_invariants() {
    // Token wipe: zero wipe, overkill wipe, and saturating u64::MAX boundary.
    assert_eq!(
        check_token_wipe_conservation_pure(10, 5, 0, 0),
        (15, 0, true)
    );
    assert_eq!(
        check_token_wipe_conservation_pure(10, 5, 99, 99),
        (0, 15, true)
    );
    assert_eq!(
        check_token_wipe_conservation_pure(u64::MAX, 1, 0, 0),
        (u64::MAX, 0, true)
    );

    // Monarch crown transfer requires positive damage against current crown holder.
    let crown = MonarchState { crown_holder: 2 };
    assert_eq!(transfer_monarch_on_combat_damage(crown, 0, 2, 0), crown);
    assert_eq!(transfer_monarch_on_combat_damage(crown, 0, 1, 5), crown);
    assert_eq!(
        transfer_monarch_on_combat_damage(crown, 3, 2, 1),
        MonarchState { crown_holder: 3 }
    );
    assert_eq!(
        transfer_monarch_on_combat_damage(crown, 2, 2, 4),
        MonarchState { crown_holder: 2 }
    );

    // Goad legality matrix: self-attack always illegal; forced fallback to goader.
    assert!(!validate_goaded_attack_pure(1, 0, 1, true).legal);
    assert!(!validate_goaded_attack_pure(1, 0, 1, false).legal);
    assert!(!validate_goaded_attack_pure(1, 0, 0, true).legal);
    assert!(validate_goaded_attack_pure(1, 0, 2, true).legal);
    assert!(validate_goaded_attack_pure(1, 0, 0, false).legal);
    assert!(!validate_goaded_attack_pure(1, 0, 2, false).legal);

    // Complex board-state suite is deterministic across repeated calls.
    let s1 = run_complex_board_state_qa_suite();
    let s2 = run_complex_board_state_qa_suite();
    assert_eq!(s1, s2);
    assert!(s1.all_passed);
}

#[test]
fn soak_axis_names_unique_serde_roundtrip_and_zero_seed_run() {
    let mut names = BTreeSet::new();
    for axis in SoakAxisKind::ALL {
        assert!(names.insert(axis.as_str()), "duplicate axis name");
        let encoded = serde_json::to_string(&axis).expect("serialize axis");
        let decoded: SoakAxisKind = serde_json::from_str(&encoded).expect("deserialize axis");
        assert_eq!(decoded, axis);
    }
    assert_eq!(names.len(), 11);

    // Seed 0 completes all 11 axes with zero violations and satisfies scorecard.
    let report = run_extended_qa_soak(0);
    assert!(report.all_passed);
    assert_eq!(report.total_violations, 0);
    let card = compute_release_readiness_scorecard(&report);
    assert!(card.ready_for_playtest);
    assert!(card.blocking_issues.is_empty());
}
