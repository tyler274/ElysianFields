use ef_commander_matchmaker::{
    COMMANDER_DRAW_PTS, COMMANDER_LOSS_PTS, COMMANDER_WIN_PTS, CommanderPodResult, EloConfig,
    GameResult, MatchFormat, MatchOutcome, MatchOutcomeScore, MatchmakerConfig, MatchmakerError,
    MatchmakerQueue, MatchmakerSnapshot, QueueEntry, SWISS_DRAW_PTS, SWISS_WIN_PTS,
    SeasonDecayConfig, SeasonLeaderboard, SeasonTier, TournamentBracketEngine, TournamentFormat,
    assess_rule0_compatibility, canonicalize_rule0_tag, expected_score_bps, fnv1a_64, fnv1a_64_hex,
    rule0_pair_conflicts, showcase_commander_matchmaker, showcase_commander_matchmaker_json,
};
use std::collections::{BTreeMap, BTreeSet};

fn make_entry(
    id: &str,
    bracket: u8,
    elo: i32,
    tags: &[&str],
    allow_adjacent: bool,
    wait_ticks: u32,
) -> QueueEntry {
    QueueEntry::new(
        id,
        bracket,
        elo,
        MatchFormat::Commander,
        tags,
        allow_adjacent,
    )
    .expect("valid queue entry")
    .with_wait_ticks(wait_ticks)
}

#[test]
fn queue_rejects_invalid_bracket_and_empty_id() {
    assert_eq!(
        QueueEntry::new("", 3, 1500, MatchFormat::Commander, ["no-mass-ld"], false),
        Err(MatchmakerError::EmptyPlayerId)
    );
    assert_eq!(
        QueueEntry::new("p1", 0, 1500, MatchFormat::Commander, ["no-mass-ld"], false),
        Err(MatchmakerError::InvalidBracket(0))
    );
    assert_eq!(
        QueueEntry::new("p1", 6, 1500, MatchFormat::Commander, ["no-mass-ld"], false),
        Err(MatchmakerError::InvalidBracket(6))
    );
}

#[test]
fn queue_rejects_duplicate_enqueue_and_supports_dequeue() {
    let mut queue = MatchmakerQueue::default();
    queue
        .enqueue(make_entry("alice", 3, 1500, &["no-mass-ld"], true, 0))
        .expect("enqueue alice");
    assert_eq!(
        queue.enqueue(make_entry("alice", 3, 1500, &["no-mass-ld"], true, 0)),
        Err(MatchmakerError::DuplicatePlayer("alice".to_string()))
    );
    let removed = queue.dequeue("alice").expect("dequeue alice");
    assert_eq!(removed.player_id, "alice");
    assert!(queue.is_empty());
    assert_eq!(
        queue.dequeue("alice"),
        Err(MatchmakerError::UnknownPlayer("alice".to_string()))
    );
}

#[test]
fn strict_bracket_and_rule0_matching_forms_exact_pod() {
    let mut queue = MatchmakerQueue::default();
    for (id, elo) in [("p1", 1500), ("p2", 1520), ("p3", 1490), ("p4", 1510)] {
        queue
            .enqueue(make_entry(
                id,
                3,
                elo,
                &["no-mass-ld", "proxies-ok"],
                false,
                0,
            ))
            .expect("enqueue");
    }
    let pods = queue.match_pods();
    assert_eq!(pods.len(), 1);
    let pod = &pods[0];
    assert_eq!(pod.players.len(), 4);
    assert_eq!(pod.anchor_bracket, 3);
    assert!(!pod.balance.expanded_bracket);
    assert!(!pod.balance.relaxed_rule0);
    assert_eq!(pod.balance.bracket_match_bps, 10_000);
    assert_eq!(pod.balance.rule0_overlap_bps, 10_000);
    assert_eq!(pod.balance.elo_spread, 30);
    assert!(queue.is_empty());
}

#[test]
fn strict_matching_does_not_mix_brackets_without_wait_expansion() {
    let mut queue = MatchmakerQueue::default();
    queue
        .enqueue(make_entry("a", 2, 1400, &[], true, 0))
        .unwrap();
    queue
        .enqueue(make_entry("b", 2, 1410, &[], true, 0))
        .unwrap();
    queue
        .enqueue(make_entry("c", 3, 1420, &[], true, 0))
        .unwrap();
    queue
        .enqueue(make_entry("d", 3, 1430, &[], true, 0))
        .unwrap();
    assert!(queue.match_pods().is_empty());
    assert_eq!(queue.len(), 4);
}

#[test]
fn adjacent_bracket_expansion_requires_wait_ticks_and_opt_in() {
    let cfg = MatchmakerConfig {
        bracket_expand_ticks: 4,
        rule0_expand_ticks: 2,
        ..MatchmakerConfig::default()
    };
    let mut queue = MatchmakerQueue::new(cfg).unwrap();
    queue
        .enqueue(make_entry("a", 2, 1400, &[], true, 0))
        .unwrap();
    queue
        .enqueue(make_entry("b", 2, 1410, &[], true, 0))
        .unwrap();
    queue
        .enqueue(make_entry("c", 3, 1420, &[], true, 0))
        .unwrap();
    queue
        .enqueue(make_entry("d", 3, 1430, &[], false, 0))
        .unwrap();

    queue.advance_ticks(5);
    // Player "d" did not opt in to adjacent brackets, so pod must not form.
    assert!(queue.match_pods().is_empty());

    let _ = queue.dequeue("d").unwrap();
    queue
        .enqueue(make_entry("d", 3, 1430, &[], true, 5))
        .unwrap();
    let pods = queue.match_pods();
    assert_eq!(pods.len(), 1);
    assert!(pods[0].balance.expanded_bracket);
    assert_eq!(pods[0].balance.bracket_spread, 1);
    assert_eq!(pods[0].balance.bracket_match_bps, 7_500);
}

#[test]
fn adjacent_bracket_expansion_never_jumps_two_brackets() {
    let mut queue = MatchmakerQueue::default();
    for (id, b) in [("a", 1), ("b", 1), ("c", 3), ("d", 3)] {
        queue
            .enqueue(make_entry(id, b, 1500, &[], true, 10))
            .unwrap();
    }
    assert!(queue.match_pods().is_empty());
}

#[test]
fn rule0_tag_canonicalization_and_conflicts() {
    assert_eq!(canonicalize_rule0_tag("  No_Mass LD "), "no-mass-ld");
    assert!(rule0_pair_conflicts("no-mass-ld", "MASS_LD_OK"));
    assert!(rule0_pair_conflicts("proxies-ok", "no-proxies"));
    assert!(rule0_pair_conflicts("precon-only", "cedh-ok"));
    assert!(rule0_pair_conflicts("fast-games", "slow-grindy"));
    assert!(!rule0_pair_conflicts("no-mass-ld", "proxies-ok"));

    let a: BTreeSet<String> = ["no-mass-ld", "proxies-ok"]
        .into_iter()
        .map(String::from)
        .collect();
    let b: BTreeSet<String> = ["no-mass-ld", "casual-politics"]
        .into_iter()
        .map(String::from)
        .collect();
    let assess = assess_rule0_compatibility(&[&a, &b]);
    assert!(assess.compatible);
    assert!(!assess.exact_match);
    assert_eq!(assess.shared_tags.len(), 1);
    assert!(assess.shared_tags.contains("no-mass-ld"));
    assert_eq!(assess.union_tags.len(), 3);
    assert_eq!(assess.overlap_bps, 3_333);
}

#[test]
fn relaxed_rule0_matches_compatible_tags_after_wait_but_blocks_conflicts() {
    let mut queue = MatchmakerQueue::default();
    queue
        .enqueue(make_entry(
            "a",
            3,
            1500,
            &["no-mass-ld", "fast-games"],
            false,
            0,
        ))
        .unwrap();
    queue
        .enqueue(make_entry(
            "b",
            3,
            1500,
            &["no-mass-ld", "proxies-ok"],
            false,
            0,
        ))
        .unwrap();
    queue
        .enqueue(make_entry(
            "c",
            3,
            1500,
            &["no-mass-ld", "casual-politics"],
            false,
            0,
        ))
        .unwrap();
    queue
        .enqueue(make_entry("d", 3, 1500, &["mass-ld-ok"], false, 0))
        .unwrap();

    queue.advance_ticks(4);
    // "d" conflicts with "a"/"b"/"c" via mass-ld-ok vs no-mass-ld.
    assert!(queue.match_pods().is_empty());

    let _ = queue.dequeue("d").unwrap();
    queue
        .enqueue(make_entry("d", 3, 1500, &["no-mass-ld"], false, 4))
        .unwrap();
    let pods = queue.match_pods();
    assert_eq!(pods.len(), 1);
    assert!(pods[0].balance.relaxed_rule0);
    assert!(pods[0].shared_rule0_tags.contains("no-mass-ld"));
}

#[test]
fn elo_spread_window_expands_smoothly_with_wait_ticks() {
    let cfg = MatchmakerConfig {
        base_max_elo_spread: 100,
        elo_expand_per_tick: 50,
        hard_max_elo_spread: 500,
        rule0_expand_ticks: 1,
        bracket_expand_ticks: 5,
        relaxed_min_rule0_overlap_bps: 0,
    };
    let mut queue = MatchmakerQueue::new(cfg).unwrap();
    for (id, elo) in [("a", 1200), ("b", 1300), ("c", 1400), ("d", 1450)] {
        queue
            .enqueue(make_entry(id, 3, elo, &[], false, 0))
            .unwrap();
    }
    // Spread is 250 > base 100.
    assert!(queue.match_pods().is_empty());
    // After 2 ticks: allowed = 100 + 100 = 200 < 250.
    queue.advance_ticks(2);
    assert!(queue.match_pods().is_empty());
    // After 3 ticks: allowed = 100 + 150 = 250 >= 250 -> matches!
    queue.advance_ticks(1);
    let pods = queue.match_pods();
    assert_eq!(pods.len(), 1);
    assert_eq!(pods[0].balance.elo_spread, 250);
}

#[test]
fn non_commander_formats_queue_separately_and_use_format_pod_size() {
    let mut queue = MatchmakerQueue::default();
    queue
        .enqueue(QueueEntry::new("s1", 3, 1500, MatchFormat::Standard, ["bo3"], false).unwrap())
        .unwrap();
    queue
        .enqueue(QueueEntry::new("s2", 3, 1520, MatchFormat::Standard, ["bo3"], false).unwrap())
        .unwrap();
    queue
        .enqueue(QueueEntry::new("m1", 3, 1500, MatchFormat::Modern, ["bo3"], false).unwrap())
        .unwrap();
    queue
        .enqueue(QueueEntry::new("d1", 3, 1500, MatchFormat::Draft, ["bo3"], false).unwrap())
        .unwrap();
    queue
        .enqueue(QueueEntry::new("e1", 3, 1500, MatchFormat::Sealed, ["bo3"], false).unwrap())
        .unwrap();
    queue
        .enqueue(QueueEntry::new("p1", 3, 1500, MatchFormat::Pioneer, ["bo3"], false).unwrap())
        .unwrap();
    queue
        .enqueue(
            QueueEntry::new("t1", 3, 1500, MatchFormat::TwoHeadedGiant, ["bo3"], false).unwrap(),
        )
        .unwrap();

    let std_pods = queue.match_format_pods(MatchFormat::Standard);
    assert_eq!(std_pods.len(), 1);
    assert_eq!(std_pods[0].format, MatchFormat::Standard);
    assert_eq!(std_pods[0].players.len(), 2);
    assert_eq!(queue.len(), 5);
}

#[test]
fn queue_json_roundtrip_and_digest_are_deterministic() {
    let mut queue = MatchmakerQueue::default();
    for (id, elo) in [("a", 1450), ("b", 1550), ("c", 1600)] {
        queue
            .enqueue(make_entry(id, 4, elo, &["fast-games"], true, 2))
            .unwrap();
    }
    let json = queue.to_json().expect("serialize queue");
    let restored = MatchmakerQueue::from_json(&json).expect("deserialize queue");
    assert_eq!(queue, restored);
    assert_eq!(queue.digest_fnv1a64(), restored.digest_fnv1a64());
    assert_eq!(queue.digest_hex(), restored.digest_hex());
}

#[test]
fn swiss_bo1_round_robin_has_no_rematches_for_four_players() {
    let mut engine = TournamentBracketEngine::new("swiss-bo1-4", TournamentFormat::SwissBo1);
    for (id, elo) in [("p1", 1600), ("p2", 1550), ("p3", 1500), ("p4", 1450)] {
        engine.register_player(id, elo).unwrap();
    }

    let mut seen_pairs = BTreeSet::new();
    for round in 1..=3 {
        let pairings = engine.pair_next_swiss_round().unwrap();
        assert_eq!(pairings.len(), 2);
        for p in &pairings {
            assert!(!p.is_rematch, "round {round} produced unexpected rematch");
            let b = p.player_b.as_ref().unwrap();
            let key = if p.player_a <= *b {
                (p.player_a.clone(), b.clone())
            } else {
                (b.clone(), p.player_a.clone())
            };
            assert!(seen_pairs.insert(key), "duplicate pair in round {round}");
            let outcome = engine
                .report_swiss_result(
                    &p.match_id,
                    GameResult {
                        a_wins: 1,
                        b_wins: 0,
                        draws: 0,
                    },
                )
                .unwrap();
            assert_eq!(outcome, MatchOutcome::Win);
        }
    }
    assert_eq!(seen_pairs.len(), 6);
}

#[test]
fn swiss_bo1_rejects_invalid_game_counts() {
    let mut engine = TournamentBracketEngine::new("bo1-val", TournamentFormat::SwissBo1);
    engine.register_player("a", 1500).unwrap();
    engine.register_player("b", 1500).unwrap();
    let r1 = engine.pair_next_swiss_round().unwrap();
    let err = engine
        .report_swiss_result(
            &r1[0].match_id,
            GameResult {
                a_wins: 2,
                b_wins: 0,
                draws: 0,
            },
        )
        .unwrap_err();
    assert!(matches!(err, MatchmakerError::InvalidMatchResult(_)));
}

#[test]
fn swiss_bo3_odd_count_bye_rotates_and_never_repeats_before_needed() {
    let mut engine = TournamentBracketEngine::new("swiss-bo3-5", TournamentFormat::SwissBo3);
    for (id, elo) in [
        ("a", 1600),
        ("b", 1550),
        ("c", 1500),
        ("d", 1450),
        ("e", 1400),
    ] {
        engine.register_player(id, elo).unwrap();
    }

    let mut bye_recipients = BTreeSet::new();
    for _ in 0..3 {
        let round = engine.pair_next_swiss_round().unwrap();
        let byes: Vec<_> = round.iter().filter(|p| p.is_bye).collect();
        assert_eq!(byes.len(), 1);
        assert!(
            bye_recipients.insert(byes[0].player_a.clone()),
            "same player received duplicate bye"
        );
        for p in &round {
            if !p.is_bye {
                assert!(!p.is_rematch);
                let _ = engine
                    .report_swiss_result(
                        &p.match_id,
                        GameResult {
                            a_wins: 2,
                            b_wins: 1,
                            draws: 0,
                        },
                    )
                    .unwrap();
            }
        }
    }
    assert_eq!(bye_recipients.len(), 3);
}

#[test]
fn swiss_integer_tiebreakers_omw_gw_ogw_order_standings() {
    // 4 players, 2 rounds, verify exact integer basis-point tiebreakers.
    let mut engine = TournamentBracketEngine::new("tb-check", TournamentFormat::SwissBo3);
    for (id, elo) in [("a", 1700), ("b", 1600), ("c", 1500), ("d", 1400)] {
        engine.register_player(id, elo).unwrap();
    }
    // Round 1: a beats b (2-0), c beats d (2-1)
    let r1 = engine.pair_next_swiss_round().unwrap();
    assert_eq!(r1[0].player_a, "a");
    assert_eq!(r1[0].player_b.as_deref(), Some("b"));
    let _ = engine
        .report_swiss_result(
            &r1[0].match_id,
            GameResult {
                a_wins: 2,
                b_wins: 0,
                draws: 0,
            },
        )
        .unwrap();
    let _ = engine
        .report_swiss_result(
            &r1[1].match_id,
            GameResult {
                a_wins: 2,
                b_wins: 1,
                draws: 0,
            },
        )
        .unwrap();

    // Round 2: a vs c (draw 1-1-1), b beats d (2-0)
    let r2 = engine.pair_next_swiss_round().unwrap();
    for p in &r2 {
        if (p.player_a == "a" && p.player_b.as_deref() == Some("c"))
            || (p.player_a == "c" && p.player_b.as_deref() == Some("a"))
        {
            let _ = engine
                .report_swiss_result(
                    &p.match_id,
                    GameResult {
                        a_wins: 1,
                        b_wins: 1,
                        draws: 1,
                    },
                )
                .unwrap();
        } else {
            let winner_is_b = p.player_a == "b";
            let res = if winner_is_b {
                GameResult {
                    a_wins: 2,
                    b_wins: 0,
                    draws: 0,
                }
            } else {
                GameResult {
                    a_wins: 0,
                    b_wins: 2,
                    draws: 0,
                }
            };
            let _ = engine.report_swiss_result(&p.match_id, res).unwrap();
        }
    }

    let standings = engine.swiss_standings();
    // Both 'a' and 'c' have 4 match points (1 win + 1 draw).
    assert_eq!(standings[0].match_points, SWISS_WIN_PTS + SWISS_DRAW_PTS);
    assert_eq!(standings[1].match_points, SWISS_WIN_PTS + SWISS_DRAW_PTS);
    // 'a' played b (5000 MW) and c (6667 MW) => OMW = 5834 bps.
    // 'c' played d (3333 MW floor) and a (6667 MW) => OMW = 5000 bps.
    assert_eq!(standings[0].player_id, "a");
    assert_eq!(standings[0].omw_bps, 5_834);
    assert_eq!(standings[1].player_id, "c");
    assert_eq!(standings[1].omw_bps, 5_000);
    // 'a' GW%: 2-0 (6 pts) + 1-1-1 (4 pts) = 10 / (5 * 3 = 15) = 6667 bps.
    assert_eq!(standings[0].gw_bps, 6_667);
    // 'd' MW% hits the 3333 bps floor despite 0 wins.
    let d_row = standings.iter().find(|r| r.player_id == "d").unwrap();
    assert_eq!(d_row.mw_bps, 3_333);
}

#[test]
fn swiss_blocks_advancing_with_unreported_matches() {
    let mut engine = TournamentBracketEngine::new("incomplete", TournamentFormat::SwissBo1);
    engine.register_player("a", 1500).unwrap();
    engine.register_player("b", 1500).unwrap();
    let _ = engine.pair_next_swiss_round().unwrap();
    let err = engine.pair_next_swiss_round().unwrap_err();
    assert!(matches!(err, MatchmakerError::InvalidRoundState(_)));
}

#[test]
fn swiss_standings_after_drop_retains_history_and_excludes_from_future_rounds() {
    let mut engine = TournamentBracketEngine::new("drop-test", TournamentFormat::SwissBo1);
    for id in ["a", "b", "c", "d"] {
        engine.register_player(id, 1500).unwrap();
    }
    let r1 = engine.pair_next_swiss_round().unwrap();
    for p in &r1 {
        let _ = engine
            .report_swiss_result(
                &p.match_id,
                GameResult {
                    a_wins: 1,
                    b_wins: 0,
                    draws: 0,
                },
            )
            .unwrap();
    }
    engine.drop_player("d").unwrap();
    let r2 = engine.pair_next_swiss_round().unwrap();
    assert!(
        r2.iter()
            .all(|p| p.player_a != "d" && p.player_b.as_deref() != Some("d"))
    );
    assert_eq!(r2.iter().filter(|p| p.is_bye).count(), 1);
}

#[test]
fn commander_tournament_scoring_5_win_1_draw_0_loss() {
    let mut engine = TournamentBracketEngine::new("cmd-pts", TournamentFormat::CommanderPod);
    for (id, elo) in [("p1", 1600), ("p2", 1550), ("p3", 1500), ("p4", 1450)] {
        engine.register_player(id, elo).unwrap();
    }

    let r1 = engine.pair_next_commander_round().unwrap();
    assert_eq!(r1.len(), 1);
    engine
        .report_commander_result(
            &r1[0].pod_id,
            CommanderPodResult::SingleWinner {
                winner_id: "p2".to_string(),
            },
        )
        .unwrap();

    let r2 = engine.pair_next_commander_round().unwrap();
    engine
        .report_commander_result(&r2[0].pod_id, CommanderPodResult::PodDraw)
        .unwrap();

    let standings = engine.commander_standings();
    let p2 = standings.iter().find(|r| r.player_id == "p2").unwrap();
    let p1 = standings.iter().find(|r| r.player_id == "p1").unwrap();
    assert_eq!(p2.rank, 1);
    assert_eq!(p2.points, COMMANDER_WIN_PTS + COMMANDER_DRAW_PTS);
    assert_eq!(p1.points, COMMANDER_LOSS_PTS + COMMANDER_DRAW_PTS);
}

#[test]
fn commander_tournament_handles_odd_bye_and_minimizes_repeats() {
    let mut engine = TournamentBracketEngine::new("cmd-9", TournamentFormat::CommanderPod);
    for i in 1..=9 {
        engine
            .register_player(format!("p{i}"), 1600 - i * 10)
            .unwrap();
    }
    let r1 = engine.pair_next_commander_round().unwrap();
    let tables: Vec<_> = r1.iter().filter(|t| !t.is_bye).collect();
    let byes: Vec<_> = r1.iter().filter(|t| t.is_bye).collect();
    assert_eq!(tables.len(), 2);
    assert_eq!(byes.len(), 1);
    assert_eq!(tables[0].seats.len(), 4);
    assert_eq!(tables[1].seats.len(), 4);

    for t in &tables {
        engine
            .report_commander_result(
                &t.pod_id,
                CommanderPodResult::SingleWinner {
                    winner_id: t.seats[0].clone(),
                },
            )
            .unwrap();
    }

    let r2 = engine.pair_next_commander_round().unwrap();
    let bye_r2 = r2.iter().find(|t| t.is_bye).unwrap();
    assert_ne!(bye_r2.seats[0], byes[0].seats[0]);
}

#[test]
fn commander_tournament_validates_custom_points() {
    let mut engine = TournamentBracketEngine::new("cmd-custom", TournamentFormat::CommanderPod);
    for id in ["a", "b", "c", "d"] {
        engine.register_player(id, 1500).unwrap();
    }
    let r1 = engine.pair_next_commander_round().unwrap();
    let mut bad = BTreeMap::new();
    for id in ["a", "b", "c", "d"] {
        bad.insert(id.to_string(), 3);
    }
    let err = engine
        .report_commander_result(
            &r1[0].pod_id,
            CommanderPodResult::CustomPoints { points: bad },
        )
        .unwrap_err();
    assert!(matches!(err, MatchmakerError::InvalidMatchResult(_)));
}

#[test]
fn expected_score_bps_is_symmetric_and_strictly_monotonic() {
    assert_eq!(expected_score_bps(0), 5_000);
    for diff in [25, 50, 137, 400, 775, 1200, 2000] {
        assert_eq!(
            expected_score_bps(diff) + expected_score_bps(-diff),
            10_000,
            "symmetry violated at diff={diff}"
        );
    }
    let mut prev = expected_score_bps(-1500);
    for d in (-1450..=1500).step_by(50) {
        let cur = expected_score_bps(d);
        assert!(
            cur <= prev,
            "monotonicity violated at d={d}: {cur} > {prev}"
        );
        prev = cur;
    }
}

#[test]
fn multiplayer_elo_equal_four_player_pod_exact_zero_sum_split() {
    let mut board = SeasonLeaderboard::default();
    for id in ["a", "b", "c", "d"] {
        board.register_player(id, Some(1500)).unwrap();
    }
    let before = board.total_elo_pool();
    let updates = board.record_pod_winner(&["a", "b", "c", "d"], "a").unwrap();
    let after = board.total_elo_pool();
    assert_eq!(before, after);

    let a = updates.iter().find(|u| u.player_id == "a").unwrap();
    assert_eq!(a.delta, 24);
    for loser in ["b", "c", "d"] {
        let u = updates.iter().find(|u| u.player_id == loser).unwrap();
        assert_eq!(u.delta, -8);
    }
}

#[test]
fn multiplayer_elo_conserves_pool_across_unequal_ratings_and_placements() {
    let mut board = SeasonLeaderboard::default();
    for (id, elo) in [
        ("p1", 2140),
        ("p2", 1835),
        ("p3", 1512),
        ("p4", 1290),
        ("p5", 1105),
    ] {
        board.register_player(id, Some(elo)).unwrap();
    }
    let initial_pool = board.total_elo_pool();

    let rounds = [
        vec![
            ("p4".to_string(), 4),
            ("p2".to_string(), 3),
            ("p1".to_string(), 2),
            ("p3".to_string(), 1),
        ],
        vec![
            ("p5".to_string(), 5),
            ("p1".to_string(), 0),
            ("p2".to_string(), 0),
            ("p3".to_string(), 0),
        ],
        vec![
            ("p1".to_string(), 1),
            ("p2".to_string(), 1),
            ("p4".to_string(), 1),
            ("p5".to_string(), 1),
        ],
    ];
    for scores in rounds {
        let _ = board.record_multiplayer_scores(&scores).unwrap();
        assert_eq!(board.total_elo_pool(), initial_pool);
    }
}

#[test]
fn elo_monotonicity_underdog_gains_more_than_favorite() {
    let mut board_underdog = SeasonLeaderboard::default();
    board_underdog.register_player("high", Some(1800)).unwrap();
    board_underdog.register_player("low", Some(1400)).unwrap();
    let u_underdog = board_underdog
        .record_duel("low", "high", MatchOutcomeScore::Win)
        .unwrap();
    let underdog_gain = u_underdog
        .iter()
        .find(|u| u.player_id == "low")
        .unwrap()
        .delta;

    let mut board_fav = SeasonLeaderboard::default();
    board_fav.register_player("high", Some(1800)).unwrap();
    board_fav.register_player("low", Some(1400)).unwrap();
    let u_fav = board_fav
        .record_duel("high", "low", MatchOutcomeScore::Win)
        .unwrap();
    let fav_gain = u_fav.iter().find(|u| u.player_id == "high").unwrap().delta;

    assert!(underdog_gain > fav_gain);
    assert_eq!(board_underdog.total_elo_pool(), 3200);
    assert_eq!(board_fav.total_elo_pool(), 3200);
}

#[test]
fn seasonal_tier_badges_map_all_thresholds_accurately() {
    assert_eq!(SeasonTier::from_elo(900), SeasonTier::Trailblazer);
    assert_eq!(SeasonTier::from_elo(1199), SeasonTier::Trailblazer);
    assert_eq!(SeasonTier::from_elo(1200), SeasonTier::Silver);
    assert_eq!(SeasonTier::from_elo(1399), SeasonTier::Silver);
    assert_eq!(SeasonTier::from_elo(1400), SeasonTier::Gold);
    assert_eq!(SeasonTier::from_elo(1599), SeasonTier::Gold);
    assert_eq!(SeasonTier::from_elo(1600), SeasonTier::Nameless);
    assert_eq!(SeasonTier::from_elo(1799), SeasonTier::Nameless);
    assert_eq!(SeasonTier::from_elo(1800), SeasonTier::Emanator);
    assert_eq!(SeasonTier::from_elo(1999), SeasonTier::Emanator);
    assert_eq!(SeasonTier::from_elo(2000), SeasonTier::Aeon);
    assert_eq!(SeasonTier::from_elo(2600), SeasonTier::Aeon);
}

#[test]
fn season_rollover_tracks_promotion_demotion_and_inactivity_decay() {
    let mut board = SeasonLeaderboard::new("Season 1", EloConfig::default()).unwrap();
    board.register_player("active_hi", Some(2050)).unwrap();
    board.register_player("active_lo", Some(1150)).unwrap();
    board.register_player("inactive", Some(1610)).unwrap();

    // active_hi and active_lo play one game; inactive plays zero.
    let _ = board
        .record_duel("active_hi", "active_lo", MatchOutcomeScore::Draw)
        .unwrap();

    let decay = SeasonDecayConfig {
        soft_reset_anchor: 1500,
        compression_bps: 2500,
        inactivity_decay: 40,
        decay_floor: 1000,
    };
    let summary = board.advance_season("Season 2", &decay);
    assert_eq!(summary.ended_season, "Season 1");
    assert_eq!(summary.started_season, "Season 2");
    assert_eq!(summary.players_processed, 3);
    assert!(summary.decayed.contains(&"inactive".to_string()));
    assert!(summary.total_decay_points == 40);
    assert!(summary.demoted.contains(&"active_hi".to_string()));
    assert!(summary.demoted.contains(&"inactive".to_string()));
    assert!(summary.promoted.contains(&"active_lo".to_string()));
    assert_eq!(board.season_number(), 2);
}

#[test]
fn leaderboard_top_n_orders_deterministically() {
    let mut board = SeasonLeaderboard::default();
    board.register_player("zoe", Some(1800)).unwrap();
    board.register_player("amy", Some(1800)).unwrap();
    board.register_player("bob", Some(1900)).unwrap();
    board.register_player("cal", Some(1400)).unwrap();

    let top3 = board.top_n(3);
    assert_eq!(top3.len(), 3);
    assert_eq!(top3[0].player_id, "bob");
    assert_eq!(top3[1].player_id, "amy");
    assert_eq!(top3[2].player_id, "zoe");
}

#[test]
fn unified_snapshot_json_roundtrip_and_fnv1a_digest() {
    let mut queue = MatchmakerQueue::default();
    queue
        .enqueue(make_entry("p1", 3, 1500, &["no-mass-ld"], true, 1))
        .unwrap();
    let mut tournament = TournamentBracketEngine::new("snap-t", TournamentFormat::SwissBo3);
    tournament.register_player("p1", 1500).unwrap();
    tournament.register_player("p2", 1520).unwrap();
    let _ = tournament.pair_next_swiss_round().unwrap();
    let mut leaderboard = SeasonLeaderboard::default();
    leaderboard.register_player("p1", Some(1500)).unwrap();
    leaderboard.register_player("p2", Some(1520)).unwrap();

    let snap = MatchmakerSnapshot {
        queue,
        tournament,
        leaderboard,
    };
    let json = snap.to_json().unwrap();
    let decoded = MatchmakerSnapshot::from_json(&json).unwrap();
    assert_eq!(snap, decoded);
    assert_eq!(snap.digest_fnv1a64(), decoded.digest_fnv1a64());
    assert_eq!(snap.digest_hex(), decoded.digest_hex());
    assert_eq!(snap.digest_hex().len(), 16);
}

#[test]
fn fnv1a_matches_standard_reference_vectors() {
    assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    assert_eq!(fnv1a_64_hex(b"foobar"), "85944171f73967e8");
}

#[test]
fn showcase_commander_matchmaker_is_populated_and_deterministic() {
    let s1 = showcase_commander_matchmaker();
    let s2 = showcase_commander_matchmaker();
    assert_eq!(s1, s2);
    assert_eq!(s1.matched_pods.len(), 2);
    assert_eq!(s1.swiss_standings.len(), 5);
    assert_eq!(s1.commander_standings.len(), 4);
    assert_eq!(s1.top_players.len(), 5);
    assert_eq!(s1.season_transition.started_season, "Season 2");
    assert!(!s1.digest_hex.is_empty());

    let json = showcase_commander_matchmaker_json();
    assert!(json.contains("\"digest_hex\""));
    assert!(json.contains("\"matched_pods\""));
}
