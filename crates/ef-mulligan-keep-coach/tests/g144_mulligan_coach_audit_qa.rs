#![forbid(unsafe_code)]

use ef_mulligan_keep_coach::{
    ALL_LAND_SCORE_CAP_BPS, MULLIGAN_BPS_SCALE, OpeningHandProfile, ZERO_LAND_SCORE_CAP_BPS,
    evaluate_opening_hand_keep_score_pure, hypergeom_at_least_bps, hypergeom_pmf,
    opening_hand_score_digest, prob_to_bps,
};

#[test]
fn hypergeometric_and_prob_to_bps_sanitize_non_finite_and_invalid_bounds() {
    assert_eq!(prob_to_bps(f64::NAN), 0);
    assert_eq!(prob_to_bps(f64::INFINITY), 0);
    assert_eq!(prob_to_bps(f64::NEG_INFINITY), 0);
    assert_eq!(prob_to_bps(-0.5), 0);
    assert_eq!(prob_to_bps(1.5), MULLIGAN_BPS_SCALE);

    assert_eq!(hypergeom_pmf(0, 0, 0, 0), 0.0);
    assert_eq!(hypergeom_pmf(10, 11, 7, 1), 0.0);
    assert_eq!(hypergeom_at_least_bps(0, 0, 0, 1), 0);
    assert_eq!(hypergeom_at_least_bps(99, 36, 7, 0), MULLIGAN_BPS_SCALE);

    let p = hypergeom_pmf(99, 36, 7, 3);
    assert!(p.is_finite() && (0.0..=1.0).contains(&p));
    assert!(hypergeom_at_least_bps(99, 36, 7, 3) <= MULLIGAN_BPS_SCALE);
}

#[test]
fn opening_hand_score_caps_extremes_and_produces_deterministic_digest() {
    let zero_lands = OpeningHandProfile {
        hand_size: 7,
        land_count: 0,
        colors_needed_mask: 0b00011,
        colors_available_mask: 0,
        early_plays_mv1_to_2: 3,
        mid_plays_mv3: 2,
        high_mv_clunk: 2,
        fixing_sources: 0,
    };
    let s0 = evaluate_opening_hand_keep_score_pure(zero_lands);
    assert!(s0.total_keep_score_bps <= ZERO_LAND_SCORE_CAP_BPS);

    let all_lands = OpeningHandProfile {
        hand_size: 7,
        land_count: 7,
        colors_needed_mask: 0,
        colors_available_mask: 0b11111,
        early_plays_mv1_to_2: 0,
        mid_plays_mv3: 0,
        high_mv_clunk: 0,
        fixing_sources: 3,
    };
    let s7 = evaluate_opening_hand_keep_score_pure(all_lands);
    assert!(s7.total_keep_score_bps <= ALL_LAND_SCORE_CAP_BPS);

    assert_eq!(
        opening_hand_score_digest(s0, 500),
        opening_hand_score_digest(s0, 500)
    );
    assert_ne!(
        opening_hand_score_digest(s0, 500),
        opening_hand_score_digest(s7, -200)
    );
}
