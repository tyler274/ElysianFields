//! G148.41 E2E tests for `ef-mtg-tournament`: deterministic Swiss pairing,
//! repeat-avoidance, odd-count bye handling, and tiebreaker floor/ceil guards.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_tournament::{
    SwissEntrantRecord, TIEBREAKER_CEIL_BPS, TIEBREAKER_FLOOR_BPS, average_opponent_tiebreaker_bps,
    pair_swiss_round_no_repeats, verify_swiss_round_plan, win_percentage_bps_clamped_pure,
};

#[test]
fn swiss_tiebreakers_clamp_zero_round_empty_and_extreme_values() {
    assert_eq!(win_percentage_bps_clamped_pure(0, 0), TIEBREAKER_FLOOR_BPS);
    assert_eq!(win_percentage_bps_clamped_pure(100, 1), TIEBREAKER_CEIL_BPS);
    assert_eq!(average_opponent_tiebreaker_bps(&[]), TIEBREAKER_FLOOR_BPS);
    let avg = average_opponent_tiebreaker_bps(&[0, 5_000, u16::MAX]);
    assert!((TIEBREAKER_FLOOR_BPS..=TIEBREAKER_CEIL_BPS).contains(&avg));
}

#[test]
fn swiss_pairing_avoids_repeats_handles_byes_and_is_deterministic() {
    let entrants = vec![
        SwissEntrantRecord {
            player_id: 1,
            match_points: 6,
            received_bye: false,
            prior_opponents: BTreeSet::from([2]),
        },
        SwissEntrantRecord {
            player_id: 2,
            match_points: 6,
            received_bye: false,
            prior_opponents: BTreeSet::from([1]),
        },
        SwissEntrantRecord {
            player_id: 3,
            match_points: 3,
            received_bye: false,
            prior_opponents: BTreeSet::new(),
        },
        SwissEntrantRecord {
            player_id: 4,
            match_points: 3,
            received_bye: true,
            prior_opponents: BTreeSet::new(),
        },
        SwissEntrantRecord {
            player_id: 5,
            match_points: 0,
            received_bye: false,
            prior_opponents: BTreeSet::new(),
        },
    ];

    let plan_a = pair_swiss_round_no_repeats(&entrants).expect("valid odd swiss pairing");
    let plan_b = pair_swiss_round_no_repeats(&entrants).expect("valid odd swiss pairing");
    assert_eq!(plan_a, plan_b);
    assert!(verify_swiss_round_plan(&entrants, &plan_a).is_ok());
    assert!(plan_a.bye_player.is_some());
    assert_ne!(plan_a.bye_player, Some(4), "must not double-assign bye");
}
