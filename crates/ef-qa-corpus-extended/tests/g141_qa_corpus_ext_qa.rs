#![forbid(unsafe_code)]

use ef_qa_corpus_extended::{
    ExtendedQaSoakReport, MonarchState, SCENARIO_A_CREATURE_TOKENS, SCENARIO_A_MIN_TOKENS,
    SCENARIO_A_TREASURE_TOKENS, SCENARIO_B_STACK_DEPTH, SoakAxisKind, SoakAxisResult,
    VERIFIED_GAME_CRATES_COUNT, check_token_wipe_conservation_pure,
    compute_release_readiness_scorecard, run_complex_board_state_qa_suite, run_extended_qa_soak,
    transfer_monarch_on_combat_damage, validate_goaded_attack_pure,
};

fn canonical_report() -> ExtendedQaSoakReport {
    let results: Vec<SoakAxisResult> = SoakAxisKind::ALL
        .into_iter()
        .map(|axis| SoakAxisResult {
            axis,
            passed: true,
            checks_run: 10,
            violations: 0,
            detail: "ok".to_owned(),
            digest: 0xABCD,
        })
        .collect();
    ExtendedQaSoakReport {
        total_axes: results.len(),
        passed_axes: results.len(),
        total_violations: 0,
        all_passed: true,
        results,
        soak_digest: 0x1234,
    }
}

#[test]
fn release_readiness_scorecard_fails_closed_on_every_tampered_or_incomplete_report() {
    let clean = canonical_report();
    let card = compute_release_readiness_scorecard(&clean);
    assert!(card.ready_for_playtest);
    assert_eq!(card.game_crates_count, VERIFIED_GAME_CRATES_COUNT);
    assert_eq!(card.soak_axes_passed, SoakAxisKind::ALL.len());
    assert_eq!(card.soak_axes_total, SoakAxisKind::ALL.len());
    assert!((card.overall_score_pct - 100.0).abs() < f64::EPSILON);
    assert!(card.blocking_issues.is_empty());

    // Empty report fails closed.
    let empty = ExtendedQaSoakReport {
        total_axes: 0,
        passed_axes: 0,
        total_violations: 0,
        all_passed: true,
        results: Vec::new(),
        soak_digest: 0,
    };
    let empty_card = compute_release_readiness_scorecard(&empty);
    assert!(!empty_card.ready_for_playtest);
    assert!((empty_card.overall_score_pct - 0.0).abs() < f64::EPSILON);

    // Mismatched total_axes vs results.len() fails closed.
    let mut bad_total = clean.clone();
    bad_total.total_axes = SoakAxisKind::ALL.len() + 1;
    assert!(!compute_release_readiness_scorecard(&bad_total).ready_for_playtest);

    // Missing axis fails closed.
    let mut missing = clean.clone();
    let _ = missing.results.pop();
    missing.total_axes = missing.results.len();
    missing.passed_axes = missing.results.len();
    let missing_card = compute_release_readiness_scorecard(&missing);
    assert!(!missing_card.ready_for_playtest);
    assert!(
        missing_card
            .blocking_issues
            .iter()
            .any(|msg| msg.contains("missing soak axis"))
    );

    // Duplicate axis fails closed.
    let mut dup = clean.clone();
    dup.results[1] = dup.results[0].clone();
    let dup_card = compute_release_readiness_scorecard(&dup);
    assert!(!dup_card.ready_for_playtest);
    assert!(
        dup_card
            .blocking_issues
            .iter()
            .any(|msg| msg.contains("duplicate soak axis"))
    );

    // Zero-check axis fails closed.
    let mut zero_checks = clean.clone();
    zero_checks.results[2].checks_run = 0;
    assert!(!compute_release_readiness_scorecard(&zero_checks).ready_for_playtest);

    // Forged passed_axes or total_violations mismatches fail closed.
    let mut bad_passed = clean.clone();
    bad_passed.passed_axes -= 1;
    assert!(!compute_release_readiness_scorecard(&bad_passed).ready_for_playtest);

    let mut bad_violations = clean.clone();
    bad_violations.total_violations = 1;
    assert!(!compute_release_readiness_scorecard(&bad_violations).ready_for_playtest);

    // False all_passed flag fails closed even when every axis row looks green.
    let mut false_flag = clean;
    false_flag.all_passed = false;
    assert!(!compute_release_readiness_scorecard(&false_flag).ready_for_playtest);
}

#[test]
fn complex_board_state_pure_invariants_and_all_five_scenarios_pass() {
    const {
        assert!(SCENARIO_A_CREATURE_TOKENS + SCENARIO_A_TREASURE_TOKENS >= SCENARIO_A_MIN_TOKENS);
    }
    assert_eq!(SCENARIO_B_STACK_DEPTH, 12);

    assert_eq!(
        check_token_wipe_conservation_pure(160, 80, 160, 0),
        (80, 160, true)
    );
    assert_eq!(
        check_token_wipe_conservation_pure(160, 80, 200, 100),
        (0, 240, true)
    );
    assert_eq!(
        check_token_wipe_conservation_pure(u64::MAX, 10, 5, 10),
        (u64::MAX - 5, 15, true)
    );

    // Monarch crown transfer only occurs on positive unblocked damage to the crown holder.
    let m0 = MonarchState { crown_holder: 1 };
    assert_eq!(
        transfer_monarch_on_combat_damage(m0, 2, 1, 0).crown_holder,
        1
    );
    assert_eq!(
        transfer_monarch_on_combat_damage(m0, 2, 3, 5).crown_holder,
        1
    );
    assert_eq!(
        transfer_monarch_on_combat_damage(m0, 2, 1, 4).crown_holder,
        2
    );

    // Goad blocks self-attacks and blocks attacking the goader when another target exists.
    assert!(!validate_goaded_attack_pure(0, 1, 0, true).legal);
    assert!(!validate_goaded_attack_pure(0, 1, 1, true).legal);
    assert!(validate_goaded_attack_pure(0, 1, 2, true).legal);
    assert!(validate_goaded_attack_pure(0, 1, 1, false).legal);

    let suite = run_complex_board_state_qa_suite();
    assert!(suite.all_passed);
    assert_eq!(suite.total_scenarios, 5);
    assert_eq!(suite.passed_scenarios, 5);
    assert!(suite.scenario_a_token_swarm_wipe.passed);
    assert!(suite.scenario_a_token_swarm_wipe.zone_conserved);
    assert_eq!(suite.scenario_a_token_swarm_wipe.dangling_token_ids, 0);
    assert!(suite.scenario_b_deep_stack_lifo.passed);
    assert!(suite.scenario_b_deep_stack_lifo.lifo_exact);
    assert!(suite.scenario_b_deep_stack_lifo.all_items_accounted);
    assert!(suite.scenario_c_contested_stack_autopass.passed);
    assert!(suite.scenario_d_simultaneous_sba.passed);
    assert!(suite.scenario_e_monarch_goad_ante.passed);
}

#[test]
fn extended_qa_soak_covers_all_eleven_axes_deterministically() {
    let seed = 0x2026_1417_6000_0001;
    let first = run_extended_qa_soak(seed);
    let second = run_extended_qa_soak(seed);
    assert_eq!(first, second);
    assert_eq!(first.total_axes, SoakAxisKind::ALL.len());
    assert_eq!(first.passed_axes, SoakAxisKind::ALL.len());
    assert_eq!(first.total_violations, 0);
    assert!(first.all_passed);
    for result in &first.results {
        assert!(
            result.passed,
            "axis {:?} failed: {}",
            result.axis, result.detail
        );
        assert_eq!(result.violations, 0);
        assert!(result.checks_run > 0);
    }

    let card = compute_release_readiness_scorecard(&first);
    assert!(card.ready_for_playtest);
    assert!(card.blocking_issues.is_empty());

    // Seed sensitivity: alternate seed yields a different soak digest.
    let alt = run_extended_qa_soak(seed ^ 0x55AA);
    assert_ne!(first.soak_digest, alt.soak_digest);
    assert!(alt.all_passed);
}
