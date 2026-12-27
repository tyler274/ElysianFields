use ef_mulligan_keep_coach::coach::MAX_SCORE_BPS;
use ef_mulligan_keep_coach::opening_hand_keep_score_bounds::{
    ALL_LAND_SCORE_CAP_BPS, KeepOrMulligan, OPENING_HAND_KEEP_BOUNDS_KANI_HARNESS_COUNT,
    OpeningHandProfile, UNCASTABLE_COLOR_SCORE_CAP_BPS, ZERO_LAND_SCORE_CAP_BPS,
    evaluate_opening_hand_keep_score_pure, london_mulligan_ev_delta_bps_pure,
    london_mulligan_expected_next_score_bps_pure, opening_hand_score_digest,
    recommend_mulligan_action_pure,
};

#[test]
fn opening_hand_keep_score_caps_and_component_bounds() {
    assert_eq!(OPENING_HAND_KEEP_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MAX_SCORE_BPS, 10_000);

    let strong = OpeningHandProfile {
        hand_size: 7,
        land_count: 3,
        colors_needed_mask: 0b00110,
        colors_available_mask: 0b00110,
        early_plays_mv1_to_2: 2,
        mid_plays_mv3: 2,
        high_mv_clunk: 0,
        fixing_sources: 3,
    };
    let s = evaluate_opening_hand_keep_score_pure(strong);
    assert_eq!(s.total_keep_score_bps, 10_000);
    assert!(!s.sanity_cap_applied);

    let zero_land = OpeningHandProfile {
        land_count: 0,
        ..strong
    };
    let z = evaluate_opening_hand_keep_score_pure(zero_land);
    assert!(z.total_keep_score_bps <= ZERO_LAND_SCORE_CAP_BPS);

    let all_land = OpeningHandProfile {
        land_count: 7,
        ..strong
    };
    let a = evaluate_opening_hand_keep_score_pure(all_land);
    assert!(a.total_keep_score_bps <= ALL_LAND_SCORE_CAP_BPS);

    let uncastable = OpeningHandProfile {
        colors_needed_mask: 0b00001,
        colors_available_mask: 0b10000,
        fixing_sources: 0,
        ..strong
    };
    let u = evaluate_opening_hand_keep_score_pure(uncastable);
    assert!(u.total_keep_score_bps <= UNCASTABLE_COLOR_SCORE_CAP_BPS);
    assert!(u.sanity_cap_applied);
}

#[test]
fn london_mulligan_ev_delta_favors_free_mulligan_and_is_deterministic() {
    let weak = OpeningHandProfile {
        hand_size: 7,
        land_count: 0,
        colors_needed_mask: 0b00011,
        colors_available_mask: 0b00000,
        early_plays_mv1_to_2: 2,
        mid_plays_mv3: 1,
        high_mv_clunk: 1,
        fixing_sources: 0,
    };
    let b = evaluate_opening_hand_keep_score_pure(weak);
    let baseline = 7_000;

    let free_next = london_mulligan_expected_next_score_bps_pure(baseline, 1, 1);
    let paid_next = london_mulligan_expected_next_score_bps_pure(baseline, 1, 0);
    assert_eq!(free_next, baseline);
    assert!(free_next > paid_next);

    let ev_free = london_mulligan_ev_delta_bps_pure(b.total_keep_score_bps, baseline, 1, 1);
    let ev_paid = london_mulligan_ev_delta_bps_pure(b.total_keep_score_bps, baseline, 1, 0);
    assert!(ev_free > ev_paid);
    assert_eq!(
        recommend_mulligan_action_pure(ev_free, b.total_keep_score_bps),
        KeepOrMulligan::Mulligan
    );
    assert_eq!(
        recommend_mulligan_action_pure(ev_free, 9_000),
        KeepOrMulligan::Keep
    );
    assert_eq!(
        opening_hand_score_digest(b, ev_free),
        opening_hand_score_digest(b, ev_free)
    );
    assert_ne!(
        opening_hand_score_digest(b, ev_free),
        opening_hand_score_digest(b, ev_paid)
    );
}
