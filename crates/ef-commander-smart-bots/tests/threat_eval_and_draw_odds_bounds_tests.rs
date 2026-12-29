//! Integration tests for 4-player Commander threat scoring and bounded
//! integer hypergeometric draw-odds helpers.

use ef_commander_smart_bots::{
    COMMANDER_LETHAL_DAMAGE, DrawOddsQuery, MAX_BOARD_POWER_FACTOR_BPS, MAX_BPS,
    MAX_CARD_ADV_FACTOR_BPS, MAX_COMBO_FACTOR_BPS, MAX_COMMANDER_DMG_FACTOR_BPS,
    MAX_HYPERGEOM_DRAWS_EXACT_WINDOW, MAX_HYPERGEOM_MIN_HITS, MONARCH_THREAT_BONUS_BPS,
    OpponentThreatInput, TRUCE_THREAT_DISCOUNT_BPS, ThreatOddsError,
    bounded_hypergeom_at_least_k_clamped_bps, combine_threat_with_out_draw_odds_bps,
    evaluate_draw_odds_checked, evaluate_four_player_pod_threats, evaluate_opponent_threat_pure,
    hypergeom_at_least_one_bps, score_board_power_bps, score_card_advantage_bps,
    score_combo_pieces_bps, score_commander_damage_bps,
};
use ef_mtg_rules::{LossReason, PlayerStatus};

fn base_seat(seat_index: u8) -> OpponentThreatInput {
    OpponentThreatInput {
        seat_index,
        status: PlayerStatus::Active,
        life_total: 40,
        commander_damage_dealt_max: 0,
        commander_damage_to_viewer: 0,
        commander_on_battlefield: false,
        board_power: 0,
        evasive_creature_count: 0,
        public_combo_pieces: 0,
        public_tutor_or_engine_count: 0,
        hand_count: 4,
        extra_cards_drawn_last_cycle: 0,
        is_monarch: false,
        has_active_truce_with_viewer: false,
    }
}

#[test]
fn four_player_pod_ranking_orders_threats_and_breaks_ties_deterministically() {
    let mut s0 = base_seat(0); // Viewer
    s0.board_power = 99;
    let mut s1 = base_seat(1); // Heavy board + Monarch
    s1.board_power = 18;
    s1.evasive_creature_count = 3;
    s1.is_monarch = true;
    let mut s2 = base_seat(2); // Urgent commander lethal overrides truce!
    s2.commander_damage_dealt_max = 17;
    s2.commander_damage_to_viewer = 17;
    s2.commander_on_battlefield = true;
    s2.public_combo_pieces = 2;
    s2.has_active_truce_with_viewer = true;
    let mut s3 = base_seat(3); // Eliminated seat must be omitted
    s3.status = PlayerStatus::Lost(LossReason::ZeroOrLessLife);
    s3.board_power = 50;

    let ranking = evaluate_four_player_pod_threats(0, &[s0, s1, s2, s3]).expect("valid pod");
    assert_eq!(ranking.viewer_seat, 0);
    assert_eq!(ranking.ranked_opponents.len(), 2);
    assert_eq!(ranking.primary_target, Some(2));
    assert_eq!(ranking.urgent_commander_seats, vec![2]);
    let s2_eval = &ranking.ranked_opponents[0];
    assert!(s2_eval.breakdown.urgent_commander_lethal);
    assert_eq!(s2_eval.breakdown.truce_discount_bps, 0);
    assert!(s2_eval.breakdown.total_bps <= MAX_BPS);

    let s1_eval = &ranking.ranked_opponents[1];
    assert_eq!(
        s1_eval.breakdown.monarch_bonus_bps,
        MONARCH_THREAT_BONUS_BPS
    );

    // Non-urgent truce applies discount cleanly.
    let mut calm = base_seat(2);
    calm.board_power = 10;
    let no_truce = evaluate_opponent_threat_pure(calm);
    calm.has_active_truce_with_viewer = true;
    let with_truce = evaluate_opponent_threat_pure(calm);
    assert_eq!(with_truce.truce_discount_bps, TRUCE_THREAT_DISCOUNT_BPS);
    assert!(with_truce.total_bps < no_truce.total_bps);

    // Tie-break by ascending seat_index.
    let tied = evaluate_four_player_pod_threats(
        0,
        &[base_seat(0), base_seat(3), base_seat(1), base_seat(2)],
    )
    .expect("valid tied pod");
    let order: Vec<u8> = tied.ranked_opponents.iter().map(|e| e.seat_index).collect();
    assert_eq!(order, vec![1, 2, 3]);

    // Invalid viewer / seat rejected fail-closed.
    assert_eq!(
        evaluate_four_player_pod_threats(4, &[s0, s1, s2, s3]),
        Err(ThreatOddsError::InvalidViewerSeat { seat: 4 })
    );
    let mut bad_seat = base_seat(7);
    bad_seat.seat_index = 7;
    assert_eq!(
        evaluate_four_player_pod_threats(0, &[s0, bad_seat, s2, s3]),
        Err(ThreatOddsError::InvalidSeatIndex { seat: 7 })
    );
}

#[test]
fn threat_factor_components_respect_caps_under_extreme_inputs() {
    assert_eq!(
        score_commander_damage_bps(u32::MAX, u32::MAX, true),
        MAX_COMMANDER_DMG_FACTOR_BPS
    );
    assert_eq!(
        score_commander_damage_bps(COMMANDER_LETHAL_DAMAGE, 0, false),
        2_150
    );
    assert_eq!(
        score_board_power_bps(u32::MAX, u8::MAX),
        MAX_BOARD_POWER_FACTOR_BPS
    );
    assert_eq!(
        score_combo_pieces_bps(u8::MAX, u8::MAX),
        MAX_COMBO_FACTOR_BPS
    );
    assert_eq!(
        score_card_advantage_bps(u8::MAX, u8::MAX),
        MAX_CARD_ADV_FACTOR_BPS
    );

    let dead = OpponentThreatInput {
        status: PlayerStatus::Lost(LossReason::Conceded),
        commander_damage_dealt_max: u32::MAX,
        public_combo_pieces: u8::MAX,
        ..base_seat(2)
    };
    assert_eq!(evaluate_opponent_threat_pure(dead).total_bps, 0);
}

#[test]
fn hypergeometric_draw_odds_exact_bounds_and_validation() {
    // min_hits == 1 matches shared helper exactly.
    assert_eq!(
        bounded_hypergeom_at_least_k_clamped_bps(99, 36, 7, 1),
        hypergeom_at_least_one_bps(99, 36, 7)
    );

    // Exact analytic check: N=10, K=3, d=2, k=2 => C(3,2)/C(10,2) = 3/45 = 6.6666% => 666 bps.
    let two_of_three = evaluate_draw_odds_checked(DrawOddsQuery {
        population: 10,
        successes: 3,
        draws: 2,
        min_hits: 2,
    })
    .expect("valid query");
    assert_eq!(two_of_three.at_least_k_bps, 666);
    assert_eq!(two_of_three.miss_bps, MAX_BPS - 666);
    assert_eq!(two_of_three.single_draw_rate_bps, 3_000);
    assert!(!two_of_three.guaranteed_hit);
    assert!(!two_of_three.impossible_hit);

    // Guaranteed hit by pigeonhole principle: N=10, K=8, d=4 => min 2 hits guaranteed.
    let guaranteed = evaluate_draw_odds_checked(DrawOddsQuery {
        population: 10,
        successes: 8,
        draws: 4,
        min_hits: 2,
    })
    .expect("valid guaranteed query");
    assert_eq!(guaranteed.at_least_k_bps, MAX_BPS);
    assert_eq!(guaranteed.miss_bps, 0);
    assert!(guaranteed.guaranteed_hit);

    // Impossible hit: min_hits > successes.
    let impossible = evaluate_draw_odds_checked(DrawOddsQuery {
        population: 20,
        successes: 1,
        draws: 5,
        min_hits: 2,
    })
    .expect("valid impossible query");
    assert_eq!(impossible.at_least_k_bps, 0);
    assert!(impossible.impossible_hit);

    // Monotonicity across k = 0, 1, 2, 3, 4 on Commander opening hand (99, 36, 7).
    let p0 = bounded_hypergeom_at_least_k_clamped_bps(99, 36, 7, 0);
    let p1 = bounded_hypergeom_at_least_k_clamped_bps(99, 36, 7, 1);
    let p2 = bounded_hypergeom_at_least_k_clamped_bps(99, 36, 7, 2);
    let p3 = bounded_hypergeom_at_least_k_clamped_bps(99, 36, 7, 3);
    let p4 = bounded_hypergeom_at_least_k_clamped_bps(99, 36, 7, 4);
    assert_eq!(p0, MAX_BPS);
    assert!(p0 >= p1 && p1 >= p2 && p2 >= p3 && p3 >= p4);

    // Combine helper strictly clamped.
    assert_eq!(
        combine_threat_with_out_draw_odds_bps(9_000, MAX_BPS, 5_000),
        MAX_BPS
    );
    assert_eq!(
        combine_threat_with_out_draw_odds_bps(4_000, 5_000, 2_000),
        5_000
    );

    // Fail-closed error paths.
    assert_eq!(
        evaluate_draw_odds_checked(DrawOddsQuery {
            population: 0,
            successes: 0,
            draws: 1,
            min_hits: 1,
        }),
        Err(ThreatOddsError::ZeroPopulation)
    );
    assert_eq!(
        evaluate_draw_odds_checked(DrawOddsQuery {
            population: 10,
            successes: 11,
            draws: 1,
            min_hits: 1,
        }),
        Err(ThreatOddsError::SuccessesExceedPopulation {
            successes: 11,
            population: 10,
        })
    );
    assert_eq!(
        evaluate_draw_odds_checked(DrawOddsQuery {
            population: 40,
            successes: 5,
            draws: MAX_HYPERGEOM_DRAWS_EXACT_WINDOW + 1,
            min_hits: 1,
        }),
        Err(ThreatOddsError::TooManyDrawsForWindow {
            draws: MAX_HYPERGEOM_DRAWS_EXACT_WINDOW + 1,
            max: MAX_HYPERGEOM_DRAWS_EXACT_WINDOW,
        })
    );
    assert_eq!(
        evaluate_draw_odds_checked(DrawOddsQuery {
            population: 40,
            successes: 5,
            draws: 5,
            min_hits: MAX_HYPERGEOM_MIN_HITS + 1,
        }),
        Err(ThreatOddsError::MinHitsUnsupported {
            min_hits: MAX_HYPERGEOM_MIN_HITS + 1,
            max: MAX_HYPERGEOM_MIN_HITS,
        })
    );
}
