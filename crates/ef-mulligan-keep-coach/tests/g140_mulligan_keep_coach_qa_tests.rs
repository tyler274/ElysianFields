//! Integration QA contracts for `ef-mulligan-keep-coach`:
//! London mulligan scoring, land-ratio/color-fixing sanity caps, hypergeometric
//! odds bounds, combo-preserving bottom selection, and deterministic digests.

#![forbid(unsafe_code)]

use ef_mulligan_keep_coach::{
    ALL_LAND_SCORE_CAP_BPS, AUTO_KEEP_FLOOR_BPS, BOTTOM_FLAG_COMBO_PIECE, CommanderDeckOddsProfile,
    FreeMulliganTracker, KeepOrMulligan, MAX_COLOR_FIXING_COMPONENT_BPS,
    MAX_LAND_RATIO_COMPONENT_BPS, MAX_MANA_CURVE_COMPONENT_BPS, MAX_SCORE_BPS, MULLIGAN_BPS_SCALE,
    MulliganActionLabel, MulliganFormatPolicy, MulliganKeepCoachShowcase, MulliganVerdict,
    OpeningHandProfile, SeatRole, UNCASTABLE_COLOR_SCORE_CAP_BPS, ZERO_LAND_SCORE_CAP_BPS,
    check_bottom_count_conservation, check_odds_and_combo_protection,
    compute_bottom_priority_score, evaluate_commander_opening_hand,
    evaluate_opening_hand_keep_score_pure, hypergeom_at_least_bps, hypergeom_pmf,
    london_mulligan_ev_delta_bps_pure, london_mulligan_expected_next_score_bps_pure,
    opening_hand_score_digest, prob_to_bps, recommend_mulligan_action_pure,
    rule0_london_bottom_counts, score_color_fixing_bps_pure, score_land_ratio_bps_pure,
    score_mana_curve_bps_pure, select_commander_london_bottoms, showcase_mulligan_keep_coach,
    showcase_mulligan_keep_coach_json,
};
use ef_mulligan_keep_coach::{CardRole, ColorMask, HandCard, ManaColor, ManaPips};

#[test]
fn london_keep_score_land_ratio_color_fixing_and_sanity_caps() {
    assert_eq!(score_land_ratio_bps_pure(0, 0), 0);
    assert_eq!(score_land_ratio_bps_pure(7, 0), 0);
    assert_eq!(score_land_ratio_bps_pure(7, 7), 0);
    assert_eq!(
        score_land_ratio_bps_pure(7, 3),
        MAX_LAND_RATIO_COMPONENT_BPS
    );
    assert!(score_color_fixing_bps_pure(0b0011, 0b0011, 10) <= MAX_COLOR_FIXING_COMPONENT_BPS);
    assert!(score_mana_curve_bps_pure(10, 10, 0, 3) <= MAX_MANA_CURVE_COMPONENT_BPS);

    let zero_land = evaluate_opening_hand_keep_score_pure(OpeningHandProfile {
        hand_size: 7,
        land_count: 0,
        colors_needed_mask: 0b0001,
        colors_available_mask: 0,
        early_plays_mv1_to_2: 3,
        mid_plays_mv3: 2,
        high_mv_clunk: 0,
        fixing_sources: 3,
    });
    assert!(zero_land.total_keep_score_bps <= ZERO_LAND_SCORE_CAP_BPS);

    let all_land = evaluate_opening_hand_keep_score_pure(OpeningHandProfile {
        hand_size: 7,
        land_count: 7,
        colors_needed_mask: 0,
        colors_available_mask: 0b11111,
        early_plays_mv1_to_2: 0,
        mid_plays_mv3: 0,
        high_mv_clunk: 0,
        fixing_sources: 3,
    });
    assert!(all_land.total_keep_score_bps <= ALL_LAND_SCORE_CAP_BPS);

    let uncastable = evaluate_opening_hand_keep_score_pure(OpeningHandProfile {
        hand_size: 7,
        land_count: 3,
        colors_needed_mask: 0b00110,
        colors_available_mask: 0b00001,
        early_plays_mv1_to_2: 2,
        mid_plays_mv3: 2,
        high_mv_clunk: 0,
        fixing_sources: 0,
    });
    assert!(uncastable.total_keep_score_bps <= UNCASTABLE_COLOR_SCORE_CAP_BPS);

    let balanced = evaluate_opening_hand_keep_score_pure(OpeningHandProfile {
        hand_size: 7,
        land_count: 3,
        colors_needed_mask: 0b00011,
        colors_available_mask: 0b00011,
        early_plays_mv1_to_2: 2,
        mid_plays_mv3: 2,
        high_mv_clunk: 0,
        fixing_sources: 2,
    });
    assert!(balanced.total_keep_score_bps <= MAX_SCORE_BPS);
    assert!(balanced.total_keep_score_bps >= AUTO_KEEP_FLOOR_BPS);
    assert!(!balanced.sanity_cap_applied);

    let free_next = london_mulligan_expected_next_score_bps_pure(6_800, 1, 1);
    let paid_next = london_mulligan_expected_next_score_bps_pure(6_800, 1, 0);
    assert!(free_next >= paid_next);

    let free_delta = london_mulligan_ev_delta_bps_pure(4_000, 6_800, 1, 1);
    let paid_delta = london_mulligan_ev_delta_bps_pure(4_000, 6_800, 1, 0);
    assert!(free_delta >= paid_delta);
    assert_eq!(
        recommend_mulligan_action_pure(free_delta, 4_000),
        KeepOrMulligan::Mulligan
    );
    assert_eq!(
        recommend_mulligan_action_pure(free_delta, AUTO_KEEP_FLOOR_BPS),
        KeepOrMulligan::Keep
    );

    let d1 = opening_hand_score_digest(balanced, free_delta);
    let d2 = opening_hand_score_digest(balanced, free_delta);
    let d3 = opening_hand_score_digest(balanced, paid_delta);
    assert_eq!(d1, d2);
    assert_ne!(d1, d3);
}

#[test]
fn commander_hypergeom_odds_free_mulligans_and_combo_bottom_protection() {
    assert_eq!(prob_to_bps(f64::NAN), 0);
    assert_eq!(prob_to_bps(f64::INFINITY), 0);
    assert_eq!(prob_to_bps(-0.5), 0);
    assert_eq!(prob_to_bps(1.5), MULLIGAN_BPS_SCALE);
    assert_eq!(hypergeom_pmf(0, 0, 0, 0), 0.0);
    assert_eq!(hypergeom_at_least_bps(99, 37, 3, 0), MULLIGAN_BPS_SCALE);
    assert_eq!(hypergeom_at_least_bps(99, 37, 3, 4), 0);

    let mut pmf_sum = 0.0_f64;
    for k in 0..=3 {
        let p = hypergeom_pmf(99, 37, 3, k);
        assert!(p.is_finite() && (0.0..=1.0).contains(&p));
        pmf_sum += p;
    }
    assert!((pmf_sum - 1.0).abs() < 1e-9);

    assert!(check_bottom_count_conservation(7, 2, 1));
    assert!(check_bottom_count_conservation(7, 10, 0));
    assert!(check_odds_and_combo_protection(37, 99, 4));
    assert!(check_odds_and_combo_protection(50, 0, 2));
    assert_eq!(rule0_london_bottom_counts(7, 1, 1), (7, 0));
    assert_eq!(rule0_london_bottom_counts(7, 2, 1), (6, 1));

    let mut tracker = FreeMulliganTracker::new(MulliganFormatPolicy::commander_default());
    assert_eq!(
        tracker.next_mulligan_label,
        MulliganActionLabel::FreeDrawSeven
    );
    tracker.record_mulligan();
    assert_eq!(tracker.free_mulligans_remaining, 0);
    assert_eq!(tracker.london_bottom_count, 0);
    assert_eq!(
        tracker.next_mulligan_label,
        MulliganActionLabel::LondonBottom
    );
    tracker.record_mulligan();
    assert_eq!(tracker.london_bottom_count, 1);

    let blue = ColorMask::from_colors(&[ManaColor::Blue]);
    let black = ColorMask::from_colors(&[ManaColor::Black]);
    let dimir = blue.union(black);
    let combo_id = 42_u32;
    let hand = vec![
        HandCard::land(1, "Deep Island", blue),
        HandCard::land(2, "Dusk Swamp", black),
        HandCard::spell(
            combo_id,
            "Combo Engine",
            5,
            CardRole::Threat,
            ManaPips {
                blue: 2,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(
            4,
            "Clunky Giant",
            7,
            CardRole::Threat,
            ManaPips {
                black: 2,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(
            5,
            "Early Counter",
            2,
            CardRole::Removal,
            ManaPips {
                blue: 1,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(6, "Arcane Rock", 2, CardRole::Ramp, ManaPips::default())
            .with_mana_production(dimir, 1),
        HandCard::spell(7, "Cheap Cantrip", 1, CardRole::Draw, ManaPips::default()),
    ];

    assert!(
        compute_bottom_priority_score(5, BOTTOM_FLAG_COMBO_PIECE)
            > compute_bottom_priority_score(7, 0)
    );
    let plan = select_commander_london_bottoms(&hand, 1, dimir, &[combo_id]);
    assert_eq!(plan.bottom_card_ids, vec![4]);
    assert!(plan.kept_card_ids.contains(&combo_id));
    assert_eq!(
        plan.kept_card_ids.len() + plan.bottom_card_ids.len(),
        hand.len()
    );

    let profile = CommanderDeckOddsProfile {
        commander_colors: dimir,
        ..CommanderDeckOddsProfile::default()
    };
    let eval_a = evaluate_commander_opening_hand(
        &hand,
        &profile,
        &tracker,
        SeatRole::OnThePlay,
        &[combo_id],
    );
    let eval_b = evaluate_commander_opening_hand(
        &hand,
        &profile,
        &tracker,
        SeatRole::OnThePlay,
        &[combo_id],
    );
    assert_eq!(eval_a, eval_b);
    assert!(eval_a.score_bps <= MULLIGAN_BPS_SCALE);
    assert!(eval_a.hit_3_lands_by_t3_bps <= MULLIGAN_BPS_SCALE);
    assert!(eval_a.hit_ramp_by_t2_bps <= MULLIGAN_BPS_SCALE);
    assert!(eval_a.hit_commander_curve_bps <= MULLIGAN_BPS_SCALE);
}

#[test]
fn showcase_mulligan_coach_and_json_roundtrip_are_deterministic() {
    let show_a = showcase_mulligan_keep_coach().expect("showcase succeeds");
    let show_b = showcase_mulligan_keep_coach().expect("repeat showcase succeeds");
    assert_eq!(show_a, show_b);
    assert_ne!(show_a.digest, 0);
    assert!(matches!(
        show_a.strong_keep.evaluation.verdict,
        MulliganVerdict::StrongKeep | MulliganVerdict::Keep
    ));

    let json = showcase_mulligan_keep_coach_json().expect("showcase JSON renders");
    let decoded: MulliganKeepCoachShowcase =
        serde_json::from_str(&json).expect("showcase JSON deserializes");
    assert_eq!(decoded, show_a);
}
