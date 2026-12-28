//! Regression QA suite for `ef-diff-triad-harness` covering parity/budget bounds,
//! fail-closed triad report assembly, failure-reason digest sensitivity, and
//! deterministic probe helpers.

#![forbid(unsafe_code)]

use ef_diff_triad_harness::{
    DomainStatus, GameplayDomainReport, GuiDomainReport, MAX_TRIAD_COMPARISON_BUDGET,
    RenderDomainReport, TRIAD_BPS_SCALE, TriadDiffBoundsError, TriadDomainKind,
    assemble_triad_report, check_triad_parity_accounting_pure, clamp_mismatch_threshold_bps_pure,
    evaluate_domain_checks_strict, evaluate_triad_parity_pure, mismatch_rate_bps_pure,
    probe_wcag_aa_contrast, run_rfc6901_diff_probe,
};

fn passing_render() -> RenderDomainReport {
    RenderDomainReport {
        status: DomainStatus::Passed,
        checks_passed: 4,
        checks_total: 4,
        regression_delta_count: 0,
        resolution: 64,
        scene_comparisons: 4,
        min_psnr_db: 40.0,
        min_ssim: 0.99,
        max_perceptual_edge_err: 0.01,
        nan_or_inf_count: 0,
        heatmap_png_bytes: 128,
        heatmap_png_valid: true,
        arena_soak_frames: 10,
        arena_leaked_bytes: 0,
        render_suite_hash: 11,
        arena_digest: 22,
        domain_digest: 33,
        failure_reasons: Vec::new(),
    }
}

fn passing_gameplay() -> GameplayDomainReport {
    GameplayDomainReport {
        status: DomainStatus::Passed,
        checks_passed: 5,
        checks_total: 5,
        regression_delta_count: 0,
        oracles_executed: 5,
        cross_log_fixtures_parsed: 5,
        total_divergences: 0,
        fuzz_steps_executed: 100,
        rfc6901_probe_deltas: 0,
        replay_deterministic: true,
        loop_guard_verified: true,
        gameplay_suite_hash: 44,
        fuzz_hash: 55,
        xmage_oracle_digest: 66,
        domain_digest: 77,
        failure_reasons: Vec::new(),
    }
}

fn passing_gui() -> GuiDomainReport {
    GuiDomainReport {
        status: DomainStatus::Passed,
        checks_passed: 4,
        checks_total: 4,
        regression_delta_count: 0,
        gui_scenarios_executed: 4,
        total_a11y_violations: 0,
        wcag_profiles_passed: 5,
        wcag_profiles_total: 5,
        global_min_contrast_x100: 700,
        clarity_token_count: 1024,
        clarity_cluster_count: 8,
        estimated_draw_calls: 12,
        draw_call_budget: 64,
        instant_skip_devices_verified: 4,
        max_skip_latency_ms: 0,
        guidance_matrix_distinct: true,
        clarity_collapse_ok: true,
        instant_skip_zero_ms: true,
        gui_suite_hash: 88,
        domain_digest: 99,
        failure_reasons: Vec::new(),
    }
}

#[test]
fn triad_parity_bounds_accounting_and_strict_domain_checks() {
    assert_eq!(mismatch_rate_bps_pure(0, 0), 0);
    assert_eq!(mismatch_rate_bps_pure(5, 5), TRIAD_BPS_SCALE);
    assert_eq!(mismatch_rate_bps_pure(99, 5), TRIAD_BPS_SCALE);
    assert_eq!(mismatch_rate_bps_pure(1, 10_000), 1);
    assert_eq!(clamp_mismatch_threshold_bps_pure(u16::MAX), TRIAD_BPS_SCALE);

    assert!(!check_triad_parity_accounting_pure(0, 0, 0, 0));
    assert!(!check_triad_parity_accounting_pure(u64::MAX, 1, 1, 10));
    assert!(check_triad_parity_accounting_pure(9, 1, 10, 10));

    assert_eq!(
        evaluate_triad_parity_pure(TriadDomainKind::Render, 0, 0, 0, 0, 0),
        Err(TriadDiffBoundsError::ZeroBudget)
    );
    assert!(matches!(
        evaluate_triad_parity_pure(
            TriadDomainKind::Gameplay,
            1,
            0,
            1,
            MAX_TRIAD_COMPARISON_BUDGET + 1,
            0
        ),
        Err(TriadDiffBoundsError::BudgetTooLarge { .. })
    ));
    assert!(matches!(
        evaluate_triad_parity_pure(TriadDomainKind::GuiA11y, 11, 0, 11, 10, 0),
        Err(TriadDiffBoundsError::BudgetExceeded { .. })
    ));
    assert!(matches!(
        evaluate_triad_parity_pure(TriadDomainKind::Render, u64::MAX, 1, 1, 10, 0),
        Err(TriadDiffBoundsError::AccountingMismatch { .. })
    ));
    // Sub-bps mismatch (1 / 100_000 rounds to 0 bps) must still fail strict 0-bps tolerance.
    assert!(matches!(
        evaluate_triad_parity_pure(TriadDomainKind::Gameplay, 99_999, 1, 100_000, 100_000, 0),
        Err(TriadDiffBoundsError::MismatchRateExceeded {
            rate_bps: 0,
            threshold_bps: 0,
        })
    ));

    let strict_ok = evaluate_domain_checks_strict(TriadDomainKind::Render, 4, 4, 16)
        .expect("strict passing checks");
    assert_eq!(strict_ok.mismatch_rate_bps, 0);
    assert!(evaluate_domain_checks_strict(TriadDomainKind::Render, 3, 4, 16).is_err());
}

#[test]
fn triad_report_assembly_fails_closed_and_digest_tracks_reasons() {
    assert!(DomainStatus::from_outcome(true, 0).is_passed());
    assert!(!DomainStatus::from_outcome(true, 1).is_passed());
    assert!(!DomainStatus::from_outcome(false, 0).is_passed());

    let clean = assemble_triad_report(passing_render(), passing_gameplay(), passing_gui());
    assert!(clean.all_domains_passed);
    assert_eq!(clean.total_regression_deltas, 0);
    assert_eq!(clean.domains.len(), 3);

    // Even if status == Passed and regression_delta_count == 0, non-empty failure_reasons
    // forces all_domains_passed == false and changes triad_digest.
    let mut bad_render = passing_render();
    bad_render
        .failure_reasons
        .push("synthetic failure".to_owned());
    let tainted_a = assemble_triad_report(bad_render.clone(), passing_gameplay(), passing_gui());
    assert!(!tainted_a.all_domains_passed);
    assert_ne!(tainted_a.triad_digest, clean.triad_digest);

    bad_render.failure_reasons[0] = "different synthetic failure".to_owned();
    let tainted_b = assemble_triad_report(bad_render, passing_gameplay(), passing_gui());
    assert!(!tainted_b.all_domains_passed);
    assert_ne!(tainted_b.triad_digest, tainted_a.triad_digest);

    let rfc_a = run_rfc6901_diff_probe();
    let rfc_b = run_rfc6901_diff_probe();
    assert_eq!(rfc_a, rfc_b);

    let (ratio, passes) = probe_wcag_aa_contrast("#FFFFFF", "#000000").expect("wcag probe");
    assert!(passes && ratio >= 2_000);
}
