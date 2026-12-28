#![forbid(unsafe_code)]

use ef_diff_triad_harness::{
    DomainStatus, TRIAD_BPS_SCALE, TRIAD_DIFF_BOUNDS_KANI_HARNESS_COUNT,
    TRIAD_REPORT_SCHEMA_VERSION, TriadDiffBoundsError, TriadDomainKind, assemble_triad_report,
    clamp_mismatch_threshold_bps_pure, evaluate_domain_checks_strict, evaluate_triad_parity_pure,
    mismatch_rate_bps_pure, run_diff_triad_harness_showcase, run_diff_triad_harness_showcase_json,
};

#[test]
fn triad_parity_bounds_overflow_and_strict_checks() {
    assert_eq!(TRIAD_DIFF_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_mismatch_threshold_bps_pure(u16::MAX), TRIAD_BPS_SCALE);
    assert_eq!(clamp_mismatch_threshold_bps_pure(0), 0);

    // u128 widening prevents overflow on near-u64::MAX comparisons.
    assert_eq!(mismatch_rate_bps_pure(u64::MAX - 1, u64::MAX), 9_999);
    assert_eq!(mismatch_rate_bps_pure(u64::MAX, u64::MAX), TRIAD_BPS_SCALE);
    assert_eq!(mismatch_rate_bps_pure(1, u64::MAX), 0);

    // checks_passed > checks_total fails closed with AccountingMismatch.
    assert_eq!(
        evaluate_domain_checks_strict(TriadDomainKind::Gameplay, 5, 4, 10),
        Err(TriadDiffBoundsError::AccountingMismatch {
            matched: 5,
            mismatched: 0,
            compared: 4,
        })
    );

    // Zero comparisons with non-zero budget passes strict check at 0 bps.
    let zero_ok = evaluate_domain_checks_strict(TriadDomainKind::GuiA11y, 0, 0, 1)
        .expect("zero checks within budget");
    assert_eq!(zero_ok.mismatch_rate_bps, 0);

    // Threshold clamping accepts mismatched == compared when max_mismatch_bps >= 10_000.
    let full_mismatch_allowed =
        evaluate_triad_parity_pure(TriadDomainKind::Render, 0, 5, 5, 10, u16::MAX)
            .expect("clamped threshold allows 100%");
    assert_eq!(full_mismatch_allowed.threshold_bps, TRIAD_BPS_SCALE);
    assert_eq!(full_mismatch_allowed.mismatch_rate_bps, TRIAD_BPS_SCALE);

    // Overflowing matched + mismatched fails closed with AccountingMismatch.
    assert_eq!(
        evaluate_triad_parity_pure(
            TriadDomainKind::Render,
            u64::MAX,
            1,
            u64::MAX,
            1_000_000,
            10_000,
        ),
        Err(TriadDiffBoundsError::BudgetExceeded {
            compared: u64::MAX,
            budget: 1_000_000,
        })
    );
}

#[test]
fn triad_quorum_is_strictly_unanimous_and_fail_closed() {
    let base = run_diff_triad_harness_showcase();
    assert_eq!(base.schema_version, TRIAD_REPORT_SCHEMA_VERSION);
    assert_eq!(base.domains.len(), 3);
    assert!(base.all_domains_passed);
    assert_eq!(base.total_regression_deltas, 0);

    // Flipping any single domain status to Failed breaks quorum.
    let mut bad_render = base.render.clone();
    bad_render.status = DomainStatus::Failed;
    let r_failed = assemble_triad_report(bad_render, base.gameplay.clone(), base.gui.clone());
    assert!(!r_failed.all_domains_passed);
    assert_ne!(r_failed.triad_digest, base.triad_digest);

    // Non-zero regression delta fails closed even when status says Passed.
    let mut delta_gameplay = base.gameplay.clone();
    delta_gameplay.regression_delta_count = 1;
    let g_delta = assemble_triad_report(base.render.clone(), delta_gameplay, base.gui.clone());
    assert!(!g_delta.all_domains_passed);
    assert_eq!(g_delta.total_regression_deltas, 1);
    assert_ne!(g_delta.triad_digest, base.triad_digest);

    // Non-empty failure_reasons fails closed even with status Passed and 0 deltas.
    let mut reason_gui = base.gui.clone();
    reason_gui
        .failure_reasons
        .push("synthetic failure".to_owned());
    let gui_reason = assemble_triad_report(base.render.clone(), base.gameplay.clone(), reason_gui);
    assert!(!gui_reason.all_domains_passed);
    assert_ne!(gui_reason.triad_digest, base.triad_digest);

    // checks_passed < checks_total fails closed even with status Passed and 0 deltas.
    let mut short_render = base.render.clone();
    short_render.checks_passed = short_render.checks_total.saturating_sub(1);
    let r_short = assemble_triad_report(short_render, base.gameplay, base.gui);
    assert!(!r_short.all_domains_passed);
    assert_ne!(r_short.triad_digest, base.triad_digest);
}

#[test]
fn deterministic_showcase_summaries_and_ascii_json() {
    let s1 = run_diff_triad_harness_showcase();
    let s2 = run_diff_triad_harness_showcase();
    assert_eq!(s1.triad_digest, s2.triad_digest);
    assert_eq!(s1.domains, s2.domains);
    assert_eq!(s1.domains[0].domain, TriadDomainKind::Render);
    assert_eq!(s1.domains[1].domain, TriadDomainKind::Gameplay);
    assert_eq!(s1.domains[2].domain, TriadDomainKind::GuiA11y);

    let json = run_diff_triad_harness_showcase_json().expect("showcase json");
    assert!(json.is_ascii());
    let parsed: ef_diff_triad_harness::TriadDiffReport =
        serde_json::from_str(&json).expect("deserialize triad report");
    assert_eq!(parsed.triad_digest, s1.triad_digest);
    assert_eq!(parsed.all_domains_passed, s1.all_domains_passed);
}
