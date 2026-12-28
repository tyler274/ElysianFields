#![forbid(unsafe_code)]

//! G143 QA verifying repeat-free Swiss pairing, odd-field bye conservation,
//! official 33% floor tiebreaker clamping, and duplicate-entrant rejection.

use std::collections::BTreeSet;

use ef_mtg_tournament::{
    SwissEntrantRecord, SwissPairingBoundsError, TIEBREAKER_CEIL_BPS, TIEBREAKER_FLOOR_BPS,
    average_opponent_tiebreaker_bps, average_two_opponents_bps_pure, can_assign_bye_pure,
    clamp_tiebreaker_bps_pure, expected_bye_count_pure, is_repeat_pair_pure,
    pair_swiss_round_no_repeats, verify_swiss_round_plan, win_percentage_bps_clamped_pure,
};

#[test]
fn tiebreaker_floor_and_bye_eligibility_bounds_hold() {
    assert_eq!(clamp_tiebreaker_bps_pure(0), TIEBREAKER_FLOOR_BPS);
    assert_eq!(clamp_tiebreaker_bps_pure(u16::MAX), TIEBREAKER_CEIL_BPS);
    assert_eq!(win_percentage_bps_clamped_pure(0, 0), TIEBREAKER_FLOOR_BPS);
    assert_eq!(win_percentage_bps_clamped_pure(0, 9), TIEBREAKER_FLOOR_BPS);
    assert_eq!(win_percentage_bps_clamped_pure(9, 9), TIEBREAKER_CEIL_BPS);
    assert_eq!(win_percentage_bps_clamped_pure(99, 9), TIEBREAKER_CEIL_BPS);

    assert_eq!(average_opponent_tiebreaker_bps(&[]), TIEBREAKER_FLOOR_BPS);
    assert_eq!(
        average_opponent_tiebreaker_bps(&[0, 10_000]),
        average_two_opponents_bps_pure(0, 10_000)
    );

    assert_eq!(expected_bye_count_pure(4), 0);
    assert_eq!(expected_bye_count_pure(5), 1);
    assert!(can_assign_bye_pure(false, 0, 5));
    assert!(!can_assign_bye_pure(true, 0, 5));
    assert!(!can_assign_bye_pure(false, 1, 5));
    assert!(!can_assign_bye_pure(false, 0, 4));

    assert!(is_repeat_pair_pure(1u64 << 7, 7));
    assert!(!is_repeat_pair_pure(1u64 << 7, 8));
    assert!(!is_repeat_pair_pure(u64::MAX, 64));
}

#[test]
fn odd_round_swiss_pairing_avoids_repeats_and_conserves_byes() {
    let mut opp_1 = BTreeSet::new();
    let _ = opp_1.insert(2);
    let mut opp_2 = BTreeSet::new();
    let _ = opp_2.insert(1);

    let entrants = vec![
        SwissEntrantRecord {
            player_id: 1,
            match_points: 3,
            received_bye: true,
            prior_opponents: opp_1,
        },
        SwissEntrantRecord {
            player_id: 2,
            match_points: 0,
            received_bye: false,
            prior_opponents: opp_2,
        },
        SwissEntrantRecord {
            player_id: 3,
            match_points: 3,
            received_bye: false,
            prior_opponents: BTreeSet::new(),
        },
    ];

    let plan = pair_swiss_round_no_repeats(&entrants).expect("valid odd repeat-free plan");
    verify_swiss_round_plan(&entrants, &plan).expect("plan must verify");
    assert_eq!(plan.pairings.len(), 1);
    assert_eq!(
        plan.bye_player,
        Some(2),
        "bye goes to lowest-ranked eligible player"
    );

    let dup_entrants = vec![entrants[0].clone(), entrants[0].clone()];
    assert!(matches!(
        pair_swiss_round_no_repeats(&dup_entrants),
        Err(SwissPairingBoundsError::DuplicateEntrant { player_id: 1 })
    ));
}
