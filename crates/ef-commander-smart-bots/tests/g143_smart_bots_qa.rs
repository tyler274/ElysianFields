#![forbid(unsafe_code)]

use ef_commander_smart_bots::{
    DrawOddsQuery, MAX_BOARD_POWER_FACTOR_BPS, MAX_BPS, MAX_CARD_ADV_FACTOR_BPS,
    MAX_COMBO_FACTOR_BPS, MAX_COMMANDER_DMG_FACTOR_BPS, MAX_HYPERGEOM_DRAWS_EXACT_WINDOW,
    MAX_HYPERGEOM_MIN_HITS, OpponentThreatInput, ThreatOddsError,
    bounded_hypergeom_at_least_k_clamped_bps, evaluate_draw_odds_checked,
    evaluate_four_player_pod_threats, evaluate_opponent_threat_pure, score_board_power_bps,
    score_card_advantage_bps, score_combo_pieces_bps, score_commander_damage_bps,
    showcase_commander_smart_bots, showcase_commander_smart_bots_json,
};
use ef_mtg_rules::{LossReason, PlayerStatus};

fn base_opponent(seat_index: u8) -> OpponentThreatInput {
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
        hand_count: 7,
        extra_cards_drawn_last_cycle: 0,
        is_monarch: false,
        has_active_truce_with_viewer: false,
    }
}

#[test]
fn g143_threat_component_caps_truce_override_and_ranking() {
    assert!(score_commander_damage_bps(999, 999, true) <= MAX_COMMANDER_DMG_FACTOR_BPS);
    assert!(score_board_power_bps(999, 255) <= MAX_BOARD_POWER_FACTOR_BPS);
    assert!(score_combo_pieces_bps(255, 255) <= MAX_COMBO_FACTOR_BPS);
    assert!(score_card_advantage_bps(255, 255) <= MAX_CARD_ADV_FACTOR_BPS);

    let mut truce_safe = base_opponent(1);
    truce_safe.board_power = 12;
    truce_safe.has_active_truce_with_viewer = true;
    let b_safe = evaluate_opponent_threat_pure(truce_safe);
    assert!(b_safe.truce_discount_bps > 0);
    assert!(!b_safe.urgent_commander_lethal);

    // Urgent commander lethal disables truce discount so bots never ignore lethal threats.
    let mut truce_urgent = truce_safe;
    truce_urgent.commander_damage_to_viewer = 18;
    let b_urgent = evaluate_opponent_threat_pure(truce_urgent);
    assert!(b_urgent.urgent_commander_lethal);
    assert_eq!(b_urgent.truce_discount_bps, 0);
    assert!(b_urgent.total_bps > b_safe.total_bps);
    assert!(b_urgent.total_bps <= MAX_BPS);

    let mut eliminated = base_opponent(2);
    eliminated.status = PlayerStatus::Lost(LossReason::ZeroOrLessLife);
    eliminated.board_power = 99;
    assert_eq!(evaluate_opponent_threat_pure(eliminated).total_bps, 0);

    let seats = [base_opponent(0), truce_urgent, eliminated, base_opponent(3)];
    assert_eq!(
        evaluate_four_player_pod_threats(4, &seats),
        Err(ThreatOddsError::InvalidViewerSeat { seat: 4 })
    );
    let ranking = evaluate_four_player_pod_threats(0, &seats).expect("valid ranking");
    assert_eq!(ranking.primary_target, Some(1));
    assert_eq!(ranking.urgent_commander_seats, vec![1]);
    assert_eq!(ranking.ranked_opponents.len(), 2);
}

#[test]
fn g143_draw_odds_checked_bounds_and_conservation() {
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
            population: 60,
            successes: 4,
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
            population: 60,
            successes: 4,
            draws: 4,
            min_hits: MAX_HYPERGEOM_MIN_HITS + 1,
        }),
        Err(ThreatOddsError::MinHitsUnsupported {
            min_hits: MAX_HYPERGEOM_MIN_HITS + 1,
            max: MAX_HYPERGEOM_MIN_HITS,
        })
    );

    let rep = evaluate_draw_odds_checked(DrawOddsQuery {
        population: 60,
        successes: 10,
        draws: 7,
        min_hits: 2,
    })
    .expect("valid odds");
    assert_eq!(rep.at_least_k_bps + rep.miss_bps, MAX_BPS);
    assert!(!rep.guaranteed_hit);
    assert!(!rep.impossible_hit);

    assert_eq!(
        bounded_hypergeom_at_least_k_clamped_bps(60, 10, 7, 0),
        MAX_BPS
    );
    assert_eq!(
        bounded_hypergeom_at_least_k_clamped_bps(10, 5, 8, 3),
        MAX_BPS
    );
}

#[test]
fn g143_smart_bots_showcase_deterministic_and_ascii() {
    let s1 = showcase_commander_smart_bots();
    let s2 = showcase_commander_smart_bots();
    assert_eq!(s1.personalities.len(), 5);
    assert_eq!(s1.match_report, s2.match_report);

    let json = showcase_commander_smart_bots_json();
    assert!(json.is_ascii());
    assert!(!json.is_empty());
}
