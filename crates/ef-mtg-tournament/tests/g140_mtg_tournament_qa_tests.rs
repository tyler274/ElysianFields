#![forbid(unsafe_code)]
//! Integration QA tests for `ef-mtg-tournament`.

use std::collections::BTreeSet;

use ef_mtg_tournament::{
    COMMANDER_SWISS_POD_SIZE, MIN_MWP_FLOOR, SWISS_BPS_SCALE, SWISS_OMW_FLOOR_BPS,
    SwissEntrantRecord, SwissGateError, SwissPairingBoundsError, SwissPairingMatch,
    SwissPodEntrant, SwissRoundPlan, SwissTournamentConfig, SwissTournamentReport,
    TIEBREAKER_CEIL_BPS, TIEBREAKER_FLOOR_BPS, TournamentFormat, average_two_opponents_bps_pure,
    compute_tournament_banlist_hash, pair_commander_swiss_round, pair_swiss_round_no_repeats,
    run_swiss_tournament, verify_swiss_round_plan, win_percentage_bps_clamped_pure,
};

fn entrant(id: u32, pts: u32, bye: bool, prior: &[u32]) -> SwissEntrantRecord {
    SwissEntrantRecord {
        player_id: id,
        match_points: pts,
        received_bye: bye,
        prior_opponents: prior.iter().copied().collect::<BTreeSet<u32>>(),
    }
}

fn pod_entrant(
    id: &str,
    pts: u32,
    omw: u16,
    gw: u16,
    ante: bool,
    hash: u64,
    starter: bool,
) -> SwissPodEntrant {
    SwissPodEntrant {
        player_id: id.to_string(),
        match_points: pts,
        omw_bps: omw,
        game_win_bps: gw,
        ante_opt_in: ante,
        banlist_hash: hash,
        starter_deck_protected: starter,
    }
}

#[test]
fn swiss_pairing_plan_validation_bye_selection_and_tiebreak_bounds() {
    assert_eq!(TIEBREAKER_FLOOR_BPS, SWISS_OMW_FLOOR_BPS);
    assert_eq!(TIEBREAKER_CEIL_BPS, SWISS_BPS_SCALE);

    // Lowest-ranked eligible player without a prior bye receives the odd-round bye.
    let entrants = vec![
        entrant(1, 6, false, &[]),
        entrant(2, 3, false, &[]),
        entrant(3, 0, true, &[]),
        entrant(4, 3, false, &[]),
        entrant(5, 0, false, &[]),
    ];
    let plan = pair_swiss_round_no_repeats(&entrants).expect("odd round pairs cleanly");
    assert_eq!(plan.bye_player, Some(5));
    assert_eq!(plan.pairings.len(), 2);
    assert!(verify_swiss_round_plan(&entrants, &plan).is_ok());

    // Duplicate entrants rejected.
    let dup = vec![entrant(7, 0, false, &[]), entrant(7, 3, false, &[])];
    assert!(matches!(
        pair_swiss_round_no_repeats(&dup),
        Err(SwissPairingBoundsError::DuplicateEntrant { player_id: 7 })
    ));

    // Odd field missing bye rejected.
    let missing_bye = SwissRoundPlan {
        pairings: vec![
            SwissPairingMatch {
                player_a: 1,
                player_b: 2,
            },
            SwissPairingMatch {
                player_a: 3,
                player_b: 4,
            },
        ],
        bye_player: None,
    };
    assert!(matches!(
        verify_swiss_round_plan(&entrants, &missing_bye),
        Err(SwissPairingBoundsError::InvalidByeCount {
            got: 0,
            expected: 1,
            player_count: 5,
        })
    ));

    // Even field with extra bye rejected.
    let even = vec![entrant(1, 0, false, &[]), entrant(2, 0, false, &[])];
    let extra_bye = SwissRoundPlan {
        pairings: vec![],
        bye_player: Some(1),
    };
    assert!(matches!(
        verify_swiss_round_plan(&even, &extra_bye),
        Err(SwissPairingBoundsError::InvalidByeCount {
            got: 1,
            expected: 0,
            player_count: 2,
        })
    ));

    // Re-assigning a bye to a player who already had one rejected.
    let repeat_bye = SwissRoundPlan {
        bye_player: Some(3),
        ..plan.clone()
    };
    assert!(matches!(
        verify_swiss_round_plan(&entrants, &repeat_bye),
        Err(SwissPairingBoundsError::ByeAlreadyAssigned { player_id: 3 })
    ));

    // Self-pairing and unknown participants rejected.
    let self_pair = SwissRoundPlan {
        pairings: vec![SwissPairingMatch {
            player_a: 1,
            player_b: 1,
        }],
        bye_player: None,
    };
    assert!(matches!(
        verify_swiss_round_plan(&even, &self_pair),
        Err(SwissPairingBoundsError::InvalidPairingParticipant { player_id: 1 })
    ));

    let unknown = SwissRoundPlan {
        pairings: vec![SwissPairingMatch {
            player_a: 1,
            player_b: 99,
        }],
        bye_player: None,
    };
    assert!(matches!(
        verify_swiss_round_plan(&even, &unknown),
        Err(SwissPairingBoundsError::InvalidPairingParticipant { player_id: 99 })
    ));

    // Pure tiebreaker bounds and monotonicity at extreme values.
    assert_eq!(win_percentage_bps_clamped_pure(u32::MAX, u32::MAX), 10_000);
    assert_eq!(win_percentage_bps_clamped_pure(0, u32::MAX), 3_300);
    assert_eq!(average_two_opponents_bps_pure(0, 0), 3_300);
    assert_eq!(average_two_opponents_bps_pure(u16::MAX, u16::MAX), 10_000);
    assert!(
        average_two_opponents_bps_pure(4_000, 6_000)
            <= average_two_opponents_bps_pure(5_000, 6_000)
    );
}

#[test]
fn commander_swiss_multi_pod_rotation_banlist_separation_and_determinism() {
    let hash_a = compute_tournament_banlist_hash(&["Card A", "card a", "  "], &["Card B"]);
    let hash_b = compute_tournament_banlist_hash(&["Card B"], &["Card A"]);
    assert_ne!(hash_a, hash_b);

    let entrants_a = vec![
        pod_entrant("p01", 9, 7_000, 12_000, false, hash_a, true),
        pod_entrant("p02", 9, 6_500, 6_000, false, hash_a, false),
        pod_entrant("p03", 6, 6_000, 5_500, false, hash_a, false),
        pod_entrant("p04", 6, 5_500, 5_000, false, hash_a, true),
        pod_entrant("p05", 6, 5_000, 4_500, false, hash_a, false),
        pod_entrant("p06", 3, 4_500, 4_000, false, hash_a, true),
        pod_entrant("p07", 3, 4_000, 3_500, false, hash_a, false),
        pod_entrant("p08", 3, 1_000, 3_000, false, hash_a, false),
        pod_entrant("p09_bye", 0, 3_300, 0, false, hash_a, false),
        pod_entrant("p10_bye", 0, 3_300, 0, false, hash_a, false),
        pod_entrant("p_ante_only", 9, 9_000, 9_000, true, hash_a, false),
        pod_entrant("p_wrong_ban", 9, 9_000, 9_000, false, hash_b, false),
    ];
    assert_eq!(entrants_a[0].clamped_game_win_bps(), SWISS_BPS_SCALE);
    assert_eq!(entrants_a[7].clamped_omw_bps(), SWISS_OMW_FLOOR_BPS);

    let mut entrants_b = entrants_a.clone();
    entrants_b.reverse();

    let round1_a = pair_commander_swiss_round(1, false, hash_a, &entrants_a);
    let round1_b = pair_commander_swiss_round(1, false, hash_a, &entrants_b);
    assert_eq!(round1_a, round1_b);
    assert_eq!(round1_a.digest_fnv1a64, round1_b.digest_fnv1a64);
    assert_eq!(round1_a.pods.len(), 2);
    assert_eq!(round1_a.bye_player_ids, vec!["p09_bye", "p10_bye"]);
    assert_eq!(
        round1_a.rejected_players,
        vec![
            (
                "p_ante_only".to_string(),
                "ante_opt_in_mismatch".to_string()
            ),
            (
                "p_wrong_ban".to_string(),
                "banlist_hash_mismatch".to_string()
            ),
        ]
    );

    let mut seated = BTreeSet::new();
    let mut protected_total = 0u32;
    for pod in &round1_a.pods {
        assert_eq!(pod.seated_player_ids.len(), COMMANDER_SWISS_POD_SIZE);
        assert_eq!(pod.starter_decks_at_risk, 0);
        protected_total += pod.starter_protected_count;
        for pid in &pod.seated_player_ids {
            assert!(seated.insert(pid.clone()), "duplicate seat for {pid}");
        }
    }
    assert_eq!(seated.len(), 8);
    assert_eq!(protected_total, 3);

    // Round 2 rotates turn seating deterministically relative to Round 1.
    let round2 = pair_commander_swiss_round(2, false, hash_a, &entrants_a);
    assert_ne!(
        round1_a.pods[0].seated_player_ids,
        round2.pods[0].seated_player_ids
    );
    assert_ne!(round1_a.digest_fnv1a64, round2.digest_fnv1a64);

    let json = serde_json::to_string(&round1_a).expect("serialize pod pairing");
    assert!(json.is_ascii());

    let err_ante = SwissGateError::AnteOptInMismatch {
        player_id: "p_ante_only".to_string(),
        pod_ante: false,
        player_ante: true,
    };
    let err_ban = SwissGateError::BanlistHashMismatch {
        player_id: "p_wrong_ban".to_string(),
    };
    assert!(err_ante.to_string().is_ascii());
    assert!(err_ban.to_string().is_ascii());
}

#[test]
fn swiss_standings_conservation_rematch_fallback_and_determinism() {
    // 1. DuelCommander1v1 8-player 3-round Bo3.
    let duel_cfg = SwissTournamentConfig {
        player_count: 8,
        rounds: 3,
        format: TournamentFormat::DuelCommander1v1,
        seed: 0xD0E1_2026,
    };
    let duel_a = run_swiss_tournament(&duel_cfg).expect("duel swiss a");
    let duel_b = run_swiss_tournament(&duel_cfg).expect("duel swiss b");
    assert!(duel_a.passed, "{:?}", duel_a.invariant_violations);
    assert_eq!(duel_a.tournament_hash, duel_b.tournament_hash);
    assert_eq!(duel_a.standings, duel_b.standings);

    let total_wins: u32 = duel_a.standings.iter().map(|s| s.wins).sum();
    let total_losses: u32 = duel_a.standings.iter().map(|s| s.losses).sum();
    let total_played: u32 = duel_a
        .standings
        .iter()
        .map(|s| s.wins + s.losses + s.draws)
        .sum();
    assert_eq!(total_wins, total_losses);
    assert_eq!(total_played, 8 * 3);

    // Standings strictly sorted: match_points DESC, omw_pct DESC, wins DESC, player_id ASC.
    for pair in duel_a.standings.windows(2) {
        let ord = pair[1]
            .match_points
            .cmp(&pair[0].match_points)
            .then_with(|| pair[1].omw_pct.total_cmp(&pair[0].omw_pct))
            .then_with(|| pair[1].wins.cmp(&pair[0].wins))
            .then_with(|| pair[0].player_id.cmp(&pair[1].player_id));
        assert!(
            ord.is_le(),
            "standings out of order: {:?} vs {:?}",
            pair[0],
            pair[1]
        );
        assert!((MIN_MWP_FLOOR - 1e-5..=1.0 + 1e-5).contains(&pair[0].omw_pct));
    }

    // 2. Commander4p 8-player 2-round pod Swiss.
    let cmd_cfg = SwissTournamentConfig {
        player_count: 8,
        rounds: 2,
        format: TournamentFormat::Commander4p,
        seed: 0xC4ED_0002,
    };
    let cmd_report = run_swiss_tournament(&cmd_cfg).expect("commander 4p swiss");
    assert!(cmd_report.passed, "{:?}", cmd_report.invariant_violations);
    assert_eq!(cmd_report.total_matches, 4);
    assert_eq!(cmd_report.standings.len(), 8);

    // 3. Rematch fallback: 4 players across 4 rounds exceeds 3 unique opponents.
    let fallback_cfg = SwissTournamentConfig {
        player_count: 4,
        rounds: 4,
        format: TournamentFormat::ConstructedBo3,
        seed: 0xFA11_BAC4,
    };
    let fallback = run_swiss_tournament(&fallback_cfg).expect("rematch fallback swiss");
    assert!(fallback.passed, "{:?}", fallback.invariant_violations);
    assert_eq!(fallback.total_matches, 8);
    assert_eq!(fallback.standings.len(), 4);

    let json = serde_json::to_string(&fallback).expect("serialize swiss report");
    assert!(json.is_ascii());
    let decoded: SwissTournamentReport =
        serde_json::from_str(&json).expect("deserialize swiss report");
    assert_eq!(decoded, fallback);
}
