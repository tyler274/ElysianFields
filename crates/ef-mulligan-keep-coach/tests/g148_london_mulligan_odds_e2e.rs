//! G148.34 E2E tests for `ef-mulligan-keep-coach`: London Mulligan
//! hypergeometric keep-vs-mulligan coaching and NaN/Inf/empty-deck guards.

#![forbid(unsafe_code)]

use ef_mulligan_keep_coach::{
    ALL_LAND_SCORE_CAP_BPS, KeepOrMulligan, MULLIGAN_BPS_SCALE, OpeningHandProfile,
    ZERO_LAND_SCORE_CAP_BPS, evaluate_opening_hand_keep_score_pure, hypergeom_at_least_bps,
    hypergeom_pmf, london_mulligan_ev_delta_bps_pure, prob_to_bps, recommend_mulligan_action_pure,
    showcase_mulligan_keep_coach,
};

#[test]
fn london_mulligan_hypergeom_guards_nan_inf_and_empty_decks() {
    assert_eq!(prob_to_bps(f64::NAN), 0);
    assert_eq!(prob_to_bps(f64::INFINITY), 0);
    assert_eq!(prob_to_bps(f64::NEG_INFINITY), 0);
    assert_eq!(prob_to_bps(-5.0), 0);
    assert_eq!(prob_to_bps(2.5), MULLIGAN_BPS_SCALE);

    assert_eq!(hypergeom_pmf(0, 0, 0, 0), 0.0);
    assert_eq!(hypergeom_pmf(99, 120, 7, 1), 0.0);
    assert_eq!(hypergeom_pmf(99, 36, 100, 1), 0.0);
    assert_eq!(hypergeom_pmf(99, 36, 7, 8), 0.0);

    assert_eq!(hypergeom_at_least_bps(0, 0, 0, 1), 0);
    assert_eq!(hypergeom_at_least_bps(99, 36, 7, 0), MULLIGAN_BPS_SCALE);
    assert_eq!(hypergeom_at_least_bps(99, 36, 7, 8), 0);

    let p1 = hypergeom_at_least_bps(99, 36, 7, 1);
    let p2 = hypergeom_at_least_bps(99, 36, 7, 2);
    let p3 = hypergeom_at_least_bps(99, 36, 7, 3);
    assert!(p1 >= p2 && p2 >= p3);
    assert!(p1 <= MULLIGAN_BPS_SCALE);
}

#[test]
fn opening_hand_keep_vs_mulligan_bounds_and_showcase_determinism() {
    let zero_lands = OpeningHandProfile {
        hand_size: 7,
        land_count: 0,
        colors_needed_mask: 0b0011,
        colors_available_mask: 0b0011,
        early_plays_mv1_to_2: 3,
        mid_plays_mv3: 1,
        high_mv_clunk: 0,
        fixing_sources: 2,
    };
    let zero_eval = evaluate_opening_hand_keep_score_pure(zero_lands);
    assert!(zero_eval.total_keep_score_bps <= ZERO_LAND_SCORE_CAP_BPS);
    let zero_ev_delta =
        london_mulligan_ev_delta_bps_pure(zero_eval.total_keep_score_bps, 6_500, 1, 1);
    assert_eq!(
        recommend_mulligan_action_pure(zero_ev_delta, zero_eval.total_keep_score_bps),
        KeepOrMulligan::Mulligan
    );

    let all_lands = OpeningHandProfile {
        hand_size: 7,
        land_count: 7,
        colors_needed_mask: 0,
        colors_available_mask: 0b0011,
        early_plays_mv1_to_2: 0,
        mid_plays_mv3: 0,
        high_mv_clunk: 0,
        fixing_sources: 2,
    };
    let all_eval = evaluate_opening_hand_keep_score_pure(all_lands);
    assert!(all_eval.total_keep_score_bps <= ALL_LAND_SCORE_CAP_BPS);

    let good_hand = OpeningHandProfile {
        hand_size: 7,
        land_count: 3,
        colors_needed_mask: 0b0011,
        colors_available_mask: 0b0011,
        early_plays_mv1_to_2: 2,
        mid_plays_mv3: 1,
        high_mv_clunk: 0,
        fixing_sources: 1,
    };
    let good_eval = evaluate_opening_hand_keep_score_pure(good_hand);
    let good_ev_delta =
        london_mulligan_ev_delta_bps_pure(good_eval.total_keep_score_bps, 6_500, 1, 0);
    assert_eq!(
        recommend_mulligan_action_pure(good_ev_delta, good_eval.total_keep_score_bps),
        KeepOrMulligan::Keep
    );

    let s1 = showcase_mulligan_keep_coach().expect("showcase ok");
    let s2 = showcase_mulligan_keep_coach().expect("showcase ok");
    assert_eq!(s1.digest, s2.digest);
}
