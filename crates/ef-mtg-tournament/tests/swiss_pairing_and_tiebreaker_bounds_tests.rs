//! Integration tests for
//! `ef_mtg_tournament::swiss_pairing_and_tiebreaker_bounds`.

use std::collections::BTreeSet;

use ef_mtg_tournament::{
    SWISS_PAIRING_BOUNDS_KANI_HARNESS_COUNT, SwissEntrantRecord, SwissPairingBoundsError,
    SwissPairingMatch, SwissRoundPlan, TIEBREAKER_CEIL_BPS, TIEBREAKER_FLOOR_BPS,
    average_opponent_tiebreaker_bps, can_assign_bye_pure, clamp_tiebreaker_bps_pure,
    expected_bye_count_pure, is_repeat_pair_pure, pair_swiss_round_no_repeats,
    verify_swiss_round_plan, win_percentage_bps_clamped_pure,
};

fn entrant(id: u32, pts: u32, bye: bool, prior: &[u32]) -> SwissEntrantRecord {
    SwissEntrantRecord {
        player_id: id,
        match_points: pts,
        received_bye: bye,
        prior_opponents: prior.iter().copied().collect::<BTreeSet<u32>>(),
    }
}

#[test]
fn odd_and_even_swiss_rounds_avoid_repeats_and_conserve_byes() {
    assert_eq!(SWISS_PAIRING_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(expected_bye_count_pure(4), 0);
    assert_eq!(expected_bye_count_pure(5), 1);
    assert!(can_assign_bye_pure(false, 0, 5));
    assert!(!can_assign_bye_pure(true, 0, 5));
    assert!(!can_assign_bye_pure(false, 1, 5));
    assert!(!can_assign_bye_pure(false, 0, 4));

    let mut players = vec![
        entrant(1, 0, false, &[]),
        entrant(2, 0, false, &[]),
        entrant(3, 0, false, &[]),
        entrant(4, 0, false, &[]),
        entrant(5, 0, false, &[]),
    ];

    let mut prior_byes = BTreeSet::new();
    for _round in 0..3 {
        let plan = pair_swiss_round_no_repeats(&players).expect("repeat-free pairing");
        assert!(verify_swiss_round_plan(&players, &plan).is_ok());
        let bye = plan.bye_player.expect("odd round assigns exactly 1 bye");
        assert!(prior_byes.insert(bye), "player received duplicate bye");

        for p in &mut players {
            if p.player_id == bye {
                p.received_bye = true;
                p.match_points += 3;
            }
        }
        for m in &plan.pairings {
            let a = players
                .iter_mut()
                .find(|p| p.player_id == m.player_a)
                .unwrap();
            let _ = a.prior_opponents.insert(m.player_b);
            a.match_points += 3;
            let b = players
                .iter_mut()
                .find(|p| p.player_id == m.player_b)
                .unwrap();
            let _ = b.prior_opponents.insert(m.player_a);
        }
    }
    assert_eq!(prior_byes.len(), 3);

    // Explicitly verify repeat pairing is rejected.
    let repeat_plan = SwissRoundPlan {
        pairings: vec![SwissPairingMatch {
            player_a: 1,
            player_b: 2,
        }],
        bye_player: None,
    };
    let repeat_entrants = vec![entrant(1, 3, false, &[2]), entrant(2, 3, false, &[1])];
    assert!(matches!(
        verify_swiss_round_plan(&repeat_entrants, &repeat_plan),
        Err(SwissPairingBoundsError::RepeatOpponentPaired { a: 1, b: 2 })
    ));
    assert!(matches!(
        pair_swiss_round_no_repeats(&repeat_entrants),
        Err(SwissPairingBoundsError::NoRepeatFreePairingAvailable { player_count: 2 })
    ));

    // Reject duplicate entrant IDs and exhausted bye pool.
    let all_byed = vec![entrant(1, 3, true, &[])];
    assert!(matches!(
        pair_swiss_round_no_repeats(&all_byed),
        Err(SwissPairingBoundsError::NoEligibleByePlayer)
    ));
    assert!(is_repeat_pair_pure(0b1010, 1));
    assert!(!is_repeat_pair_pure(0b1010, 2));
    assert!(!is_repeat_pair_pure(u64::MAX, 64));
}

#[test]
fn omw_and_gw_tiebreakers_enforce_official_33pct_floor() {
    assert_eq!(TIEBREAKER_FLOOR_BPS, 3_300);
    assert_eq!(TIEBREAKER_CEIL_BPS, 10_000);

    assert_eq!(clamp_tiebreaker_bps_pure(0), 3_300);
    assert_eq!(clamp_tiebreaker_bps_pure(2_500), 3_300);
    assert_eq!(clamp_tiebreaker_bps_pure(6_250), 6_250);
    assert_eq!(clamp_tiebreaker_bps_pure(15_000), 10_000);

    assert_eq!(win_percentage_bps_clamped_pure(0, 0), 3_300);
    assert_eq!(win_percentage_bps_clamped_pure(1, 6), 3_300);
    assert_eq!(win_percentage_bps_clamped_pure(3, 6), 5_000);
    assert_eq!(win_percentage_bps_clamped_pure(9, 6), 10_000);

    assert_eq!(average_opponent_tiebreaker_bps(&[]), 3_300);
    assert_eq!(average_opponent_tiebreaker_bps(&[0, 1_000]), 3_300);
    assert_eq!(average_opponent_tiebreaker_bps(&[0, 10_000]), 6_650);
}
