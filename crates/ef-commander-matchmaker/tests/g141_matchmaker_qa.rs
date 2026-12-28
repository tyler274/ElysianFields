#![forbid(unsafe_code)]

//! G141.53 QA suite for `ef-commander-matchmaker`:
//! bracket/Elo bounds and conservation, queue cancel/duplicate/tick saturation,
//! Ante/decklist-visibility/banlist segregation (including Bracket 5 mismatch),
//! and deterministic digests.

use ef_commander_matchmaker::{
    DEFAULT_MAX_BRACKET_SPREAD, EloConfig, MAX_BRACKET, MAX_SEGREGATED_QUEUE_CAPACITY, MIN_BRACKET,
    MatchFormat, MatchOutcomeScore, MatchmakerConfig, MatchmakerError, MatchmakerQueue,
    PodAnteMode, PodDecklistPolicy, PodSegregationKey, PodVisibilityPolicy, QueueEntry,
    Rule0CompatibilityKey, Rule0IncompatibilityReason, Rule0MatchConfig, Rule0PodCandidate,
    SeasonLeaderboard, SegregatedPodQueue, SegregatedQueueTicket, SegregationQueueError,
    age_wait_ticks_pure, check_4seat_compatibility, compute_banlist_hash, expected_score_bps,
    rule0_round_digest_hex, seat_swiss_4pods, showcase_commander_matchmaker,
};

#[test]
fn bracket_elo_bounds_and_expected_score_symmetry() {
    assert_eq!(MIN_BRACKET, 1);
    assert_eq!(MAX_BRACKET, 5);
    assert_eq!(
        QueueEntry::new(
            "   ",
            3,
            1500,
            MatchFormat::Commander,
            ["no-mass-ld"],
            false
        ),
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
    assert!(QueueEntry::new("p1", 5, 1500, MatchFormat::Commander, ["cedh-ok"], false).is_ok());

    for bad_cfg in [
        MatchmakerConfig {
            base_max_elo_spread: -1,
            ..MatchmakerConfig::default()
        },
        MatchmakerConfig {
            elo_expand_per_tick: -5,
            ..MatchmakerConfig::default()
        },
        MatchmakerConfig {
            base_max_elo_spread: 400,
            hard_max_elo_spread: 300,
            ..MatchmakerConfig::default()
        },
        MatchmakerConfig {
            relaxed_min_rule0_overlap_bps: 10_001,
            ..MatchmakerConfig::default()
        },
    ] {
        assert!(MatchmakerQueue::new(bad_cfg).is_err());
    }

    let cfg = MatchmakerConfig::default();
    assert_eq!(cfg.allowed_elo_spread(u32::MAX), cfg.hard_max_elo_spread);

    for diff in [0_i32, 50, 200, 400, 1_200, 10_000, i32::MAX] {
        let pos = expected_score_bps(diff);
        let neg = expected_score_bps(-diff);
        assert!((0..=10_000).contains(&pos));
        assert_eq!(pos + neg, 10_000, "Elo symmetry failed at diff={diff}");
    }

    // Zero-sum Elo pool conservation across 1v1 and 4-player pod updates.
    let mut board = SeasonLeaderboard::new("S1", EloConfig::default()).expect("valid board");
    for pid in ["a", "b", "c", "d"] {
        board.register_player(pid, Some(1500)).expect("register");
    }
    let initial_pool = board.total_elo_pool();
    let _ = board.record_duel("a", "b", MatchOutcomeScore::Win).unwrap();
    assert_eq!(board.total_elo_pool(), initial_pool);
    let _ = board.record_pod_winner(&["a", "b", "c", "d"], "c").unwrap();
    assert_eq!(board.total_elo_pool(), initial_pool);
}

#[test]
fn queue_timeout_cancel_duplicate_and_tick_saturation() {
    let mut queue = MatchmakerQueue::default();
    let p1 = QueueEntry::new("p1", 3, 1500, MatchFormat::Commander, ["no-mass-ld"], true).unwrap();
    queue.enqueue(p1.clone()).expect("enqueue p1");
    assert_eq!(
        queue.enqueue(p1),
        Err(MatchmakerError::DuplicatePlayer("p1".to_string()))
    );
    assert_eq!(
        queue.dequeue("missing"),
        Err(MatchmakerError::UnknownPlayer("missing".to_string()))
    );
    let removed = queue.dequeue("p1").expect("cancel p1");
    assert_eq!(removed.player_id, "p1");
    assert!(queue.is_empty());

    // Conflicting Rule-0 tags never match even after u32::MAX tick aging.
    for (id, tag) in [
        ("a", "no-mass-ld"),
        ("b", "no-mass-ld"),
        ("c", "no-mass-ld"),
        ("d", "mass-ld-ok"),
    ] {
        queue
            .enqueue(QueueEntry::new(id, 3, 1500, MatchFormat::Commander, [tag], true).unwrap())
            .unwrap();
    }
    queue.advance_ticks(u32::MAX);
    assert!(queue.entries().iter().all(|e| e.wait_ticks == u32::MAX));
    assert!(queue.match_pods().is_empty());

    // JSON persistence roundtrip preserves exact digest.
    let json = queue.to_json().expect("serialize queue");
    let reloaded = MatchmakerQueue::from_json(&json).expect("reload queue");
    assert_eq!(reloaded.digest_fnv1a64(), queue.digest_fnv1a64());
}

#[test]
fn segregated_pod_queue_visibility_ante_and_bracket5_discrepancy() {
    assert_eq!(age_wait_ticks_pure(u64::MAX, u64::MAX), u64::MAX);

    let mut q = SegregatedPodQueue::new();
    let key_closed = PodSegregationKey::standard_closed();
    let key_ante = PodSegregationKey {
        ante_mode: PodAnteMode::AnteEnabled,
        ..key_closed
    };
    let key_open = PodSegregationKey {
        visibility: PodVisibilityPolicy::Open,
        ..key_closed
    };
    let key_custom = PodSegregationKey {
        override_digest: 0xDEAD_BEEF,
        ..key_closed
    };

    // Brackets 0 and 6 fail closed; Bracket 5 (cEDH) enqueues and forms a pod cleanly.
    assert_eq!(
        q.enqueue(SegregatedQueueTicket {
            player_id: 901,
            bracket: 0,
            wait_ticks: 0,
            key: key_closed,
        }),
        Err(SegregationQueueError::InvalidBracket {
            player_id: 901,
            bracket: 0,
        })
    );
    assert_eq!(
        q.enqueue(SegregatedQueueTicket {
            player_id: 902,
            bracket: 6,
            wait_ticks: 0,
            key: key_closed,
        }),
        Err(SegregationQueueError::InvalidBracket {
            player_id: 902,
            bracket: 6,
        })
    );
    for id in 910..914_u64 {
        q.enqueue(SegregatedQueueTicket {
            player_id: id,
            bracket: MAX_BRACKET,
            wait_ticks: 1,
            key: key_closed,
        })
        .expect("bracket 5 ticket accepted");
    }
    let b5_pods = q.form_segregated_pods(DEFAULT_MAX_BRACKET_SPREAD);
    assert_eq!(b5_pods.len(), 1);
    assert_eq!(b5_pods[0].min_bracket, MAX_BRACKET);
    assert_eq!(b5_pods[0].max_bracket, MAX_BRACKET);
    assert_eq!(b5_pods[0].bracket_spread, 0);
    assert!(b5_pods[0].within_spread_cap);
    assert!(q.is_empty());

    // 3 players in each of 4 distinct keys must NEVER mix into a pod.
    let mut next_id = 1_u64;
    for key in [key_closed, key_ante, key_open, key_custom] {
        for _ in 0..3 {
            q.enqueue(SegregatedQueueTicket {
                player_id: next_id,
                bracket: 3,
                wait_ticks: 0,
                key,
            })
            .unwrap();
            next_id += 1;
        }
    }
    assert!(
        q.form_segregated_pods(DEFAULT_MAX_BRACKET_SPREAD)
            .is_empty()
    );

    // Adding a 4th ticket for each key forms exactly 4 strictly isolated pods.
    for key in [key_closed, key_ante, key_open, key_custom] {
        q.enqueue(SegregatedQueueTicket {
            player_id: next_id,
            bracket: 3,
            wait_ticks: 10,
            key,
        })
        .unwrap();
        next_id += 1;
    }
    let pods = q.form_segregated_pods(DEFAULT_MAX_BRACKET_SPREAD);
    assert_eq!(pods.len(), 4);
    for pod in &pods {
        assert!(pod.within_spread_cap);
    }
    assert!(q.is_empty());

    // Queue enforces MAX_SEGREGATED_QUEUE_CAPACITY (256).
    for id in 0..MAX_SEGREGATED_QUEUE_CAPACITY as u64 {
        q.enqueue(SegregatedQueueTicket {
            player_id: id,
            bracket: 2,
            wait_ticks: 0,
            key: key_closed,
        })
        .expect("under capacity");
    }
    assert!(matches!(
        q.enqueue(SegregatedQueueTicket {
            player_id: 99_999,
            bracket: 2,
            wait_ticks: 0,
            key: key_closed,
        }),
        Err(SegregationQueueError::QueueFull { .. })
    ));
}

#[test]
fn rule0_pod_matcher_banlist_parity_and_determinism() {
    let h1 = compute_banlist_hash(&[" Sol Ring ", "Mana Crypt"], &["Coalition Victory"]);
    let h2 = compute_banlist_hash(&["mana crypt", "sol ring", ""], &["coalition victory"]);
    assert_eq!(h1, h2);

    let base_key = Rule0CompatibilityKey {
        banlist_hash: h1,
        visibility_code: PodDecklistPolicy::Hidden.code(),
        bracket: 2,
        ante_opt_in: false,
    };
    assert_eq!(check_4seat_compatibility([base_key; 4], 1), Ok(()));
    assert_eq!(
        check_4seat_compatibility(
            [
                base_key,
                base_key,
                base_key,
                Rule0CompatibilityKey {
                    banlist_hash: h1 + 1,
                    ..base_key
                }
            ],
            1
        ),
        Err(Rule0IncompatibilityReason::BanlistHashMismatch)
    );
    assert_eq!(
        check_4seat_compatibility(
            [
                base_key,
                base_key,
                base_key,
                Rule0CompatibilityKey {
                    visibility_code: PodDecklistPolicy::Open.code(),
                    ..base_key
                }
            ],
            1
        ),
        Err(Rule0IncompatibilityReason::VisibilityMismatch)
    );
    assert_eq!(
        check_4seat_compatibility(
            [
                base_key,
                base_key,
                base_key,
                Rule0CompatibilityKey {
                    ante_opt_in: true,
                    ..base_key
                }
            ],
            1
        ),
        Err(Rule0IncompatibilityReason::AnteOptInMismatch)
    );
    assert_eq!(
        check_4seat_compatibility(
            [
                base_key,
                base_key,
                base_key,
                Rule0CompatibilityKey {
                    bracket: 4,
                    ..base_key
                }
            ],
            1
        ),
        Err(Rule0IncompatibilityReason::BracketSpreadExceeded)
    );

    let cands: Vec<Rule0PodCandidate> = (0..8)
        .map(|i| Rule0PodCandidate {
            player_id: format!("p{i}"),
            banlist_hash: h1,
            visibility_policy: if i < 4 {
                PodDecklistPolicy::Hidden
            } else {
                PodDecklistPolicy::Open
            },
            bracket: 2,
            ante_opt_in: false,
            match_points: i as u32,
            opp_match_win_bps: 5_000,
            game_win_bps: 5_000,
            rating_elo: 1_500,
        })
        .collect();
    let s1 = seat_swiss_4pods(1, &cands, Rule0MatchConfig::default());
    let s2 = seat_swiss_4pods(1, &cands, Rule0MatchConfig::default());
    assert_eq!(s1, s2);
    assert_eq!(s1.pods.len(), 2);
    assert!(s1.unmatched_player_ids.is_empty());
    assert_eq!(s1.round_digest_hex, rule0_round_digest_hex(&s1));

    let sc1 = showcase_commander_matchmaker();
    let sc2 = showcase_commander_matchmaker();
    assert_eq!(sc1, sc2);
}
