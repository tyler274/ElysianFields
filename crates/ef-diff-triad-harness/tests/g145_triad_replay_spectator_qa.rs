#![forbid(unsafe_code)]

use ef_diff_triad_harness::{
    MAX_TRIAD_COMPARISON_BUDGET, TRIAD_BPS_SCALE, clamp_mismatch_threshold_bps_pure,
    mismatch_rate_bps_pure, run_diff_triad_harness_showcase,
};

#[test]
fn triad_harness_showcase_is_deterministic_and_passes_all_domains() {
    let r1 = run_diff_triad_harness_showcase();
    let r2 = run_diff_triad_harness_showcase();
    assert!(r1.all_domains_passed);
    assert_eq!(r1.triad_digest, r2.triad_digest);
    assert_eq!(r1.render.nan_or_inf_count, 0);
    assert!(r1.render.min_psnr_db.is_finite());
}

#[test]
fn triad_mismatch_rate_and_threshold_bounds_handle_zero_and_caps() {
    assert_eq!(mismatch_rate_bps_pure(0, 0), 0);
    assert_eq!(mismatch_rate_bps_pure(5, 0), 0);
    assert_eq!(mismatch_rate_bps_pure(10, 10), TRIAD_BPS_SCALE);
    assert_eq!(clamp_mismatch_threshold_bps_pure(u16::MAX), TRIAD_BPS_SCALE);
    const { assert!(MAX_TRIAD_COMPARISON_BUDGET >= 1_000) };
}
