#![forbid(unsafe_code)]
//! Regression tests for hypergeometric population bounds, O(N) table caching,
//! non-finite float clamping, and clamped mana-source odds in `ef-mulligan-keep-coach`.

use ef_mulligan_keep_coach::{
    ColorMask, CommanderDeckOddsProfile, FreeMulliganTracker, HandCard, MULLIGAN_BPS_SCALE,
    MulliganFormatPolicy, SeatRole, evaluate_commander_opening_hand, hypergeom_at_least_bps,
    hypergeom_pmf, prob_to_bps,
};

#[test]
fn hypergeom_rejects_oversized_populations_and_matches_known_values() {
    // Population above 1000 must fail closed immediately without O(N^2) CPU hangs.
    assert_eq!(hypergeom_pmf(u16::MAX, 32_768, 32_768, 16_384), 0.0);
    assert_eq!(hypergeom_at_least_bps(u16::MAX, 32_768, 32_768, 1), 0);
    assert_eq!(hypergeom_pmf(1_001, 400, 7, 3), 0.0);
    assert_eq!(hypergeom_at_least_bps(1_001, 400, 7, 1), 0);

    // Cached table evaluation at upper boundary (N = 1000) sums to 10_000 bps.
    assert_eq!(hypergeom_at_least_bps(1_000, 400, 7, 0), MULLIGAN_BPS_SCALE);
    let mut sum_bps_check = 0.0_f64;
    for x in 0..=7_u16 {
        sum_bps_check += hypergeom_pmf(1_000, 400, 7, x);
    }
    assert_eq!(prob_to_bps(sum_bps_check), MULLIGAN_BPS_SCALE);
    assert_eq!(
        hypergeom_at_least_bps(99, 37, 7, 2),
        prob_to_bps((2..=7).map(|x| hypergeom_pmf(99, 37, 7, x)).sum())
    );
}

#[test]
fn prob_to_bps_handles_non_finite_and_out_of_range_floats() {
    assert_eq!(prob_to_bps(f64::NAN), 0);
    assert_eq!(prob_to_bps(f64::INFINITY), 0);
    assert_eq!(prob_to_bps(f64::NEG_INFINITY), 0);
    assert_eq!(prob_to_bps(-0.5), 0);
    assert_eq!(prob_to_bps(1.5), MULLIGAN_BPS_SCALE);
}

#[test]
fn commander_eval_clamps_overlapping_lands_and_ramp_to_library_size() {
    let hand = vec![
        HandCard::land(1, "Island", ColorMask::from_colors(&[])),
        HandCard::land(2, "Plains", ColorMask::from_colors(&[])),
    ];
    let profile = CommanderDeckOddsProfile {
        deck_size: 99,
        lands_in_deck: 60,
        ramp_in_deck: 50, // combined remaining (108) exceeds remaining library (97)
        interaction_in_deck: 5,
        combo_pieces_in_deck: 2,
        commander_mv: 4,
        commander_colors: ColorMask::NONE,
    };
    let tracker = FreeMulliganTracker::new(MulliganFormatPolicy::commander_default());
    let eval = evaluate_commander_opening_hand(&hand, &profile, &tracker, SeatRole::OnThePlay, &[]);

    // Every remaining card is a mana source, so hitting 2 more mana by T4 is certain (10_000 bps).
    assert_eq!(eval.hit_commander_curve_bps, MULLIGAN_BPS_SCALE);
}
