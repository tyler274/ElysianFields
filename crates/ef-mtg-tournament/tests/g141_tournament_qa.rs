//! Extended QA tests for `ef-mtg-tournament` covering Swiss pairing conservation,
//! repeat avoidance, odd-round bye guards, tiebreaker floor/ceil bounds, malformed
//! rosters, and deterministic standings.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_tournament::{
    SwissEntrantRecord, SwissPairingBoundsError, SwissTournamentConfig, TIEBREAKER_CEIL_BPS,
    TIEBREAKER_FLOOR_BPS, TournamentError, TournamentFormat, average_opponent_tiebreaker_bps,
    can_assign_bye_pure, clamp_tiebreaker_bps_pure, expected_bye_count_pure, is_repeat_pair_pure,
    pair_swiss_round_no_repeats, run_swiss_tournament, verify_swiss_round_plan,
    win_percentage_bps_clamped_pure,
};

#[test]
fn odd_field_swiss_pairing_conserves_players_byes_and_avoids_repeats() {
    assert_eq!(expected_bye_count_pure(0), 0);
    assert_eq!(expected_bye_count_pure(4), 0);
    assert_eq!(expected_bye_count_pure(5), 1);
    assert!(can_assign_bye_pure(false, 0, 5));
    assert!(!can_assign_bye_pure(true, 0, 5));
    assert!(!can_assign_bye_pure(false, 1, 5));
    assert!(!is_repeat_pair_pure(u64::MAX, 64));

    let entrants: Vec<SwissEntrantRecord> = (1..=5)
        .map(|id| SwissEntrantRecord {
            player_id: id,
            match_points: u32::from(id == 1) * 3,
            received_bye: id == 5,
            prior_opponents: BTreeSet::new(),
        })
        .collect();
    let plan = pair_swiss_round_no_repeats(&entrants).expect("odd-field pairing succeeds");
    assert_eq!(plan.pairings.len(), 2);
    assert!(plan.bye_player.is_some());
    assert_ne!(plan.bye_player, Some(5));
    verify_swiss_round_plan(&entrants, &plan).expect("plan verified");

    let dup_entrants = vec![entrants[0].clone(), entrants[0].clone()];
    assert!(matches!(
        pair_swiss_round_no_repeats(&dup_entrants),
        Err(SwissPairingBoundsError::DuplicateEntrant { .. })
    ));
}

#[test]
fn tiebreaker_helpers_clamp_to_official_floor_and_ceiling() {
    assert_eq!(clamp_tiebreaker_bps_pure(0), TIEBREAKER_FLOOR_BPS);
    assert_eq!(clamp_tiebreaker_bps_pure(u16::MAX), TIEBREAKER_CEIL_BPS);
    assert_eq!(win_percentage_bps_clamped_pure(0, 0), TIEBREAKER_FLOOR_BPS);
    assert_eq!(win_percentage_bps_clamped_pure(0, 9), TIEBREAKER_FLOOR_BPS);
    assert_eq!(win_percentage_bps_clamped_pure(999, 9), TIEBREAKER_CEIL_BPS);
    assert_eq!(average_opponent_tiebreaker_bps(&[]), TIEBREAKER_FLOOR_BPS);
    assert_eq!(
        average_opponent_tiebreaker_bps(&[0, 1_000, 10_000]),
        (u32::from(TIEBREAKER_FLOOR_BPS) * 2 + u32::from(TIEBREAKER_CEIL_BPS)) as u16 / 3
    );
}

#[test]
fn swiss_tournament_rejects_bad_rosters_and_produces_deterministic_standings() {
    assert!(matches!(
        run_swiss_tournament(&SwissTournamentConfig {
            player_count: 0,
            rounds: 2,
            format: TournamentFormat::ConstructedBo3,
            seed: 1,
        }),
        Err(TournamentError::InvalidPlayerCount { .. })
    ));
    assert!(matches!(
        run_swiss_tournament(&SwissTournamentConfig {
            player_count: 4,
            rounds: 0,
            format: TournamentFormat::ConstructedBo3,
            seed: 1,
        }),
        Err(TournamentError::InvalidRoundCount(0))
    ));

    let cfg = SwissTournamentConfig {
        player_count: 4,
        rounds: 2,
        format: TournamentFormat::ConstructedBo3,
        seed: 0xABCD_1234,
    };
    let report_a = run_swiss_tournament(&cfg).expect("swiss run A");
    let report_b = run_swiss_tournament(&cfg).expect("swiss run B");
    assert!(report_a.passed);
    assert_eq!(report_a.tournament_hash, report_b.tournament_hash);
    assert_eq!(report_a.standings, report_b.standings);
    assert_eq!(report_a.standings.len(), 4);
    assert_eq!(report_a.total_matches, 4);
}
