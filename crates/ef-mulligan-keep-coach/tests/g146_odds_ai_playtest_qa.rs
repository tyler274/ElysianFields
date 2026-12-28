#![forbid(unsafe_code)]
//! G146 hypergeometric draw-odds conservation and London free-mulligan QA suite
//! for `ef-mulligan-keep-coach`.

use ef_mulligan_keep_coach::{
    FreeMulliganTracker, MULLIGAN_BPS_SCALE, MulliganActionLabel, MulliganFormatPolicy,
    hypergeom_at_least_bps, hypergeom_pmf, rule0_london_bottom_counts,
};

#[test]
fn g146_hypergeom_pmf_conserves_probability_and_stays_finite() {
    let sum: f64 = (0..=7).map(|x| hypergeom_pmf(99, 37, 7, x)).sum();
    assert!(sum.is_finite());
    assert!((sum - 1.0).abs() < 1e-9, "pmf sum drifted: {sum}");

    for (n, k, d, x) in [
        (0, 0, 0, 0),
        (10, 20, 5, 1),
        (10, 5, 20, 1),
        (10, 5, 5, 10),
        (u16::MAX, 10, 7, 2),
    ] {
        let p = hypergeom_pmf(n, k, d, x);
        assert!(p.is_finite() && (0.0..=1.0).contains(&p));
        assert_eq!(p, 0.0);
    }

    assert_eq!(hypergeom_at_least_bps(99, 37, 7, 0), MULLIGAN_BPS_SCALE);
    assert_eq!(hypergeom_at_least_bps(99, 0, 7, 1), 0);
    assert!(hypergeom_at_least_bps(99, 37, 7, 2) <= MULLIGAN_BPS_SCALE);
}

#[test]
fn g146_london_free_mulligan_tracker_conserves_kept_plus_bottom() {
    let policy = MulliganFormatPolicy::commander_default();
    assert_eq!(policy.total_free_mulligans(), 1);
    let mut tracker = FreeMulliganTracker::new(policy);
    assert_eq!(
        tracker.next_mulligan_label,
        MulliganActionLabel::FreeDrawSeven
    );
    assert!(tracker.ux_hint().is_ascii());

    tracker.record_mulligan();
    assert_eq!(tracker.mulligans_taken, 1);
    assert_eq!(tracker.london_bottom_count, 0);
    assert_eq!(
        tracker.next_mulligan_label,
        MulliganActionLabel::LondonBottom
    );

    tracker.record_mulligan();
    assert_eq!(tracker.mulligans_taken, 2);
    assert_eq!(tracker.london_bottom_count, 1);

    for mull in 0..=12 {
        let (kept, bottom) = rule0_london_bottom_counts(7, mull, 1);
        assert_eq!(kept + bottom, 7);
    }
    let (kept_max, bottom_max) = rule0_london_bottom_counts(7, u8::MAX, 1);
    assert_eq!(kept_max, 0);
    assert_eq!(bottom_max, 7);
}
