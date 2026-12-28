#![forbid(unsafe_code)]

use ef_diff_triad_harness::{
    DomainStatus, GameplayDomainConfig, RenderDomainConfig, TriadDiffBoundsError, TriadDomainKind,
    evaluate_domain_checks_strict, evaluate_triad_parity_pure, run_gameplay_domain,
    run_render_domain,
};

#[test]
fn strict_zero_threshold_rejects_sub_bps_mismatch() {
    assert_eq!(
        evaluate_domain_checks_strict(TriadDomainKind::Render, 99_999, 100_000, 100_000),
        Err(TriadDiffBoundsError::MismatchRateExceeded {
            rate_bps: 0,
            threshold_bps: 0,
        })
    );
    assert_eq!(
        evaluate_triad_parity_pure(TriadDomainKind::Gameplay, 99_999, 1, 100_000, 100_000, 0),
        Err(TriadDiffBoundsError::MismatchRateExceeded {
            rate_bps: 0,
            threshold_bps: 0,
        })
    );
    assert!(
        evaluate_triad_parity_pure(TriadDomainKind::Gameplay, 99_999, 1, 100_000, 100_000, 1)
            .is_ok()
    );
}

#[test]
fn gameplay_domain_fails_closed_on_zero_or_extreme_loop_guard_steps() {
    for bad_steps in [0_usize, 4_097, usize::MAX] {
        let cfg = GameplayDomainConfig {
            seed_count: 1,
            steps_per_seed: 2,
            loop_guard_max_steps: bad_steps,
            ..GameplayDomainConfig::default()
        };
        let report = run_gameplay_domain(&cfg).expect("gameplay domain must not panic or OOM");
        assert_eq!(report.status, DomainStatus::Failed);
        assert!(!report.loop_guard_verified);
        assert!(report.regression_delta_count >= 1);
    }
}

#[test]
fn render_domain_rejects_non_finite_injected_psnr_and_keeps_report_finite() {
    for bad_psnr in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let cfg = RenderDomainConfig {
            resolution: 16,
            injected_psnr_override_db: Some(bad_psnr),
            verify_heatmap_png: false,
            ..RenderDomainConfig::default()
        };
        let report = run_render_domain(&cfg).expect("render domain run");
        assert_eq!(report.status, DomainStatus::Failed);
        assert!(report.nan_or_inf_count >= 1);
        assert!(report.min_psnr_db.is_finite());
        assert!(report.regression_delta_count >= 2);
    }
}
