#![forbid(unsafe_code)]

use ef_mulligan_keep_coach::{
    ALL_LAND_SCORE_CAP_BPS, AUTO_KEEP_FLOOR_BPS, CardRole, CoachError, ColorMask, FormatKind,
    HandCard, HandContext, KeepOrMulligan, MAX_HAND_SIZE, MAX_SCORE_BPS, MIN_HAND_SIZE,
    MULLIGAN_BPS_SCALE, ManaColor, ManaPips, MulliganKeepCoach, MulliganVerdict,
    OpeningHandProfile, SeatRole, UNCASTABLE_COLOR_SCORE_CAP_BPS, ZERO_LAND_SCORE_CAP_BPS,
    evaluate_opening_hand_keep_score_pure, hypergeom_at_least_bps,
    london_mulligan_ev_delta_bps_pure, london_mulligan_expected_next_score_bps_pure,
    opening_hand_score_digest, prob_to_bps, recommend_mulligan_action_pure,
};

fn build_balanced_hand() -> Vec<HandCard> {
    vec![
        HandCard::land(1, "Plains", ColorMask::from_colors(&[ManaColor::White])),
        HandCard::land(2, "Island", ColorMask::from_colors(&[ManaColor::Blue])),
        HandCard::land(
            3,
            "Hallowed Fountain",
            ColorMask::from_colors(&[ManaColor::White, ManaColor::Blue]),
        ),
        HandCard::spell(
            4,
            "Esper Sentinel",
            1,
            CardRole::Draw,
            ManaPips {
                white: 1,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(5, "Arcane Signet", 2, CardRole::Ramp, ManaPips::default()),
        HandCard::spell(
            6,
            "Counterspell",
            2,
            CardRole::Counter,
            ManaPips {
                blue: 2,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(
            7,
            "Sunfall",
            5,
            CardRole::BoardWipe,
            ManaPips {
                white: 2,
                ..ManaPips::default()
            },
        ),
    ]
}

#[test]
fn coach_rejects_short_oversized_and_duplicate_hands_and_caps_extremes() {
    let coach = MulliganKeepCoach::new();
    let ctx = HandContext {
        format: FormatKind::Commander,
        seat: SeatRole::OnThePlay,
        mulligan_count: 0,
        deck_colors: ColorMask::from_colors(&[ManaColor::White, ManaColor::Blue]),
    };

    // Short (< MIN_HAND_SIZE) and oversized (> MAX_HAND_SIZE) hands fail closed.
    let short_hand: Vec<HandCard> = build_balanced_hand().into_iter().take(3).collect();
    assert_eq!(
        coach.evaluate_hand(&short_hand, &ctx),
        Err(CoachError::InvalidHandSize {
            size: 3,
            min: MIN_HAND_SIZE,
            max: MAX_HAND_SIZE,
        })
    );

    let mut oversized = build_balanced_hand();
    oversized.push(HandCard::land(
        8,
        "Extra Plains",
        ColorMask::from_colors(&[ManaColor::White]),
    ));
    assert_eq!(
        coach.evaluate_hand(&oversized, &ctx),
        Err(CoachError::InvalidHandSize {
            size: 8,
            min: MIN_HAND_SIZE,
            max: MAX_HAND_SIZE,
        })
    );

    // Duplicate card IDs are rejected in both evaluation and bottom selection.
    let mut dup_hand = build_balanced_hand();
    dup_hand[6].id = 1;
    assert_eq!(
        coach.evaluate_hand(&dup_hand, &ctx),
        Err(CoachError::DuplicateCardId { card_id: 1 })
    );
    assert_eq!(
        coach.recommend_bottom_cards(&dup_hand, 1, &ctx),
        Err(CoachError::DuplicateCardId { card_id: 1 })
    );

    // Requesting more bottoms than cards in hand fails closed.
    let hand = build_balanced_hand();
    assert_eq!(
        coach.recommend_bottom_cards(&hand, hand.len() + 1, &ctx),
        Err(CoachError::InvalidBottomCount {
            bottom_count: hand.len() + 1,
            hand_size: hand.len(),
        })
    );

    // Zero-land opening hand is capped below Mulligan threshold.
    let zero_land: Vec<HandCard> = (1..=7_u32)
        .map(|id| {
            HandCard::spell(
                id,
                "Spell",
                2,
                CardRole::Threat,
                ManaPips {
                    white: 1,
                    ..ManaPips::default()
                },
            )
        })
        .collect();
    let zero_eval = coach.evaluate_hand(&zero_land, &ctx).expect("zero land");
    assert!(zero_eval.score_bps <= ZERO_LAND_SCORE_CAP_BPS);
    assert_eq!(zero_eval.verdict, MulliganVerdict::Mulligan);

    // All-land opening hand is capped at ALL_LAND_SCORE_CAP_BPS.
    let all_land: Vec<HandCard> = (1..=7_u32)
        .map(|id| HandCard::land(id, "Plains", ColorMask::from_colors(&[ManaColor::White])))
        .collect();
    let all_eval = coach.evaluate_hand(&all_land, &ctx).expect("all land");
    assert!(all_eval.score_bps <= ALL_LAND_SCORE_CAP_BPS);
    assert_eq!(all_eval.verdict, MulliganVerdict::Mulligan);

    // Uncastable color-locked hand is capped at UNCASTABLE_COLOR_SCORE_CAP_BPS.
    let locked: Vec<HandCard> = vec![
        HandCard::land(1, "Forest", ColorMask::from_colors(&[ManaColor::Green])),
        HandCard::land(2, "Forest", ColorMask::from_colors(&[ManaColor::Green])),
        HandCard::land(3, "Forest", ColorMask::from_colors(&[ManaColor::Green])),
        HandCard::spell(
            4,
            "Bolt",
            1,
            CardRole::Removal,
            ManaPips {
                red: 1,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(
            5,
            "Opt",
            1,
            CardRole::Draw,
            ManaPips {
                blue: 1,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(
            6,
            "Duress",
            1,
            CardRole::Removal,
            ManaPips {
                black: 1,
                ..ManaPips::default()
            },
        ),
        HandCard::spell(
            7,
            "Path",
            1,
            CardRole::Removal,
            ManaPips {
                white: 1,
                ..ManaPips::default()
            },
        ),
    ];
    let locked_eval = coach.evaluate_hand(&locked, &ctx).expect("locked");
    assert!(locked_eval.score_bps <= UNCASTABLE_COLOR_SCORE_CAP_BPS);
    assert_eq!(locked_eval.verdict, MulliganVerdict::Mulligan);
}

#[test]
fn free_first_commander_mulligan_snapshot_round_trip_and_digest() {
    let coach = MulliganKeepCoach::new();
    let hand = build_balanced_hand();

    let cmdr_m0 = HandContext {
        format: FormatKind::Commander,
        seat: SeatRole::OnThePlay,
        mulligan_count: 0,
        deck_colors: ColorMask::from_colors(&[ManaColor::White, ManaColor::Blue]),
    };
    let snap0 = coach.build_snapshot(&hand, &cmdr_m0).expect("snap0");
    assert!(snap0.evaluation.free_mulligan_available);
    assert_eq!(snap0.evaluation.expected_bottom_count, 0);
    assert!(snap0.bottom_recommendation.is_none());

    let cmdr_m2 = HandContext {
        mulligan_count: 2,
        ..cmdr_m0
    };
    let snap2 = coach.build_snapshot(&hand, &cmdr_m2).expect("snap2");
    assert!(!snap2.evaluation.free_mulligan_available);
    assert_eq!(snap2.evaluation.expected_bottom_count, 1);
    let bottom = snap2
        .bottom_recommendation
        .as_ref()
        .expect("bottom recommendation");
    assert_eq!(bottom.bottomed.len(), 1);
    assert_eq!(bottom.kept_card_ids.len(), 6);

    let json0 = coach.to_snapshot_json(&snap0).expect("json0");
    let decoded0 = coach.from_snapshot_json(&json0).expect("decoded0");
    assert_eq!(snap0, decoded0);

    let digest0 = coach.snapshot_digest(&snap0).expect("digest0");
    let digest0_repeat = coach.snapshot_digest(&decoded0).expect("digest0 repeat");
    let digest2 = coach.snapshot_digest(&snap2).expect("digest2");
    assert_eq!(digest0, digest0_repeat);
    assert_ne!(digest0, digest2);

    // Non-finite probabilities sanitize to 0 bps, out-of-range clamps cleanly.
    assert_eq!(prob_to_bps(f64::NAN), 0);
    assert_eq!(prob_to_bps(f64::INFINITY), 0);
    assert_eq!(prob_to_bps(f64::NEG_INFINITY), 0);
    assert_eq!(prob_to_bps(-10.0), 0);
    assert_eq!(prob_to_bps(2.5), MULLIGAN_BPS_SCALE);
    assert_eq!(hypergeom_at_least_bps(0, 0, 0, 1), 0);
    assert_eq!(hypergeom_at_least_bps(99, 37, 7, 0), MULLIGAN_BPS_SCALE);
}

#[test]
fn pure_keep_score_ev_delta_and_digest_bounds_are_deterministic() {
    let strong = OpeningHandProfile {
        hand_size: 7,
        land_count: 3,
        colors_needed_mask: 0b00011,
        colors_available_mask: 0b00011,
        early_plays_mv1_to_2: 2,
        mid_plays_mv3: 2,
        high_mv_clunk: 0,
        fixing_sources: 2,
    };
    let s_eval = evaluate_opening_hand_keep_score_pure(strong);
    assert!(s_eval.total_keep_score_bps >= AUTO_KEEP_FLOOR_BPS);
    assert!(s_eval.total_keep_score_bps <= MAX_SCORE_BPS);

    // Strong keep always recommends Keep even with a free mulligan available.
    let ev_free = london_mulligan_ev_delta_bps_pure(s_eval.total_keep_score_bps, 9_500, 1, 1);
    assert_eq!(
        recommend_mulligan_action_pure(ev_free, s_eval.total_keep_score_bps),
        KeepOrMulligan::Keep
    );

    // Free mulligan preserves baseline EV; paid mulligans penalize monotonically.
    let next_free = london_mulligan_expected_next_score_bps_pure(7_500, 1, 1);
    let next_paid_1 = london_mulligan_expected_next_score_bps_pure(7_500, 1, 0);
    let next_paid_2 = london_mulligan_expected_next_score_bps_pure(7_500, 2, 0);
    assert_eq!(next_free, 7_500);
    assert!(next_paid_1 < next_free);
    assert!(next_paid_2 < next_paid_1);

    let d1 = opening_hand_score_digest(s_eval, ev_free);
    let d2 = opening_hand_score_digest(s_eval, ev_free);
    let d3 = opening_hand_score_digest(s_eval, ev_free.saturating_sub(1));
    assert_eq!(d1, d2);
    assert_ne!(d1, d3);
}
