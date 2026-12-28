//! G142.39 QA regression tests for `ef-commander-matchmaker` covering:
//! - Strict Bracket `1..=5` pod segregation (`0` spread cap) and queue fairness.
//! - `SeasonLeaderboard` duplicate/self-duel/unknown-player rejections and season rollover.
//! - `TournamentBracketEngine` duplicate registration rejection and deterministic Swiss pairings.
//! - Queue FIFO ordering, persistence round-trip, and deterministic digest parity.

#![forbid(unsafe_code)]

use ef_commander_matchmaker::{
    EloConfig, MAX_BRACKET, MIN_BRACKET, MatchFormat, MatchOutcomeScore, MatchmakerError,
    MatchmakerQueue, PodSegregationKey, QueueEntry, SeasonDecayConfig, SeasonLeaderboard,
    SegregatedPodQueue, SegregatedQueueTicket, TournamentBracketEngine, TournamentFormat,
};

#[test]
fn brackets_one_through_five_stay_strictly_segregated_with_zero_spread() {
    let mut queue = SegregatedPodQueue::new();
    let key = PodSegregationKey::standard_closed();

    // Enqueue 3 players per bracket 1..=5: zero pods may mix across brackets.
    let mut next_id = 1u64;
    for bracket in MIN_BRACKET..=MAX_BRACKET {
        for _ in 0..3 {
            queue
                .enqueue(SegregatedQueueTicket {
                    player_id: next_id,
                    bracket,
                    wait_ticks: 0,
                    key,
                })
                .expect("valid bracket ticket");
            next_id += 1;
        }
    }
    assert!(queue.form_segregated_pods(0).is_empty());

    // Adding a 4th player per bracket forms exactly 5 pure single-bracket pods.
    for bracket in MIN_BRACKET..=MAX_BRACKET {
        queue
            .enqueue(SegregatedQueueTicket {
                player_id: next_id,
                bracket,
                wait_ticks: 5,
                key,
            })
            .expect("4th valid bracket ticket");
        next_id += 1;
    }
    let pods = queue.form_segregated_pods(0);
    assert_eq!(pods.len(), 5);
    for pod in &pods {
        assert_eq!(pod.min_bracket, pod.max_bracket);
        assert_eq!(pod.bracket_spread, 0);
        assert!(pod.within_spread_cap);
    }
    assert!(queue.is_empty());
}

#[test]
fn season_leaderboard_rejects_invalid_updates_and_rolls_over_cleanly() {
    let mut board = SeasonLeaderboard::new("S1", EloConfig::default()).expect("valid board");
    board.register_player("p1", Some(1600)).expect("reg p1");
    board.register_player("p2", Some(1400)).expect("reg p2");
    board.register_player("p3", Some(1500)).expect("reg p3");
    board.register_player("p4", Some(1500)).expect("reg p4");

    assert_eq!(
        board.register_player("p1", Some(1500)),
        Err(MatchmakerError::DuplicatePlayer("p1".to_owned()))
    );
    assert!(
        board
            .record_duel("p1", "p1", MatchOutcomeScore::Win)
            .is_err()
    );
    assert!(
        board
            .record_duel("p1", "missing", MatchOutcomeScore::Win)
            .is_err()
    );
    assert!(
        board
            .record_pod_winner(&["p1", "p1", "p2", "p3"], "p1")
            .is_err()
    );
    assert!(
        board
            .record_pod_winner(&["p1", "p2", "p3", "p4"], "missing")
            .is_err()
    );

    let _ = board
        .record_duel("p1", "p2", MatchOutcomeScore::Win)
        .expect("valid duel");
    let before_digest = board.digest_hex();
    let _ = board.advance_season("S2", &SeasonDecayConfig::default());
    assert_eq!(board.season_name(), "S2");
    assert_ne!(board.digest_hex(), before_digest);
    // Ratings decayed toward 1500 anchor and season counters reset.
    let p1 = board.get("p1").expect("p1");
    assert_eq!(p1.season_games, 0);
    assert_eq!(p1.season_wins, 0);
}

#[test]
fn tournament_bracket_enforces_uniqueness_and_deterministic_swiss_pairings() {
    let build_and_pair = || {
        let mut engine = TournamentBracketEngine::new("T1", TournamentFormat::SwissBo1);
        for id in ["a", "b", "c", "d"] {
            engine.register_player(id, 1500).expect("register");
        }
        assert_eq!(
            engine.register_player("a", 1500),
            Err(MatchmakerError::DuplicatePlayer("a".to_owned()))
        );
        let round1 = engine.pair_next_swiss_round().expect("pair round 1");
        assert_eq!(round1.len(), 2);
        (round1, engine.digest_hex())
    };

    let (r1, d1) = build_and_pair();
    let (r2, d2) = build_and_pair();
    assert_eq!(r1, r2);
    assert_eq!(d1, d2);
}

#[test]
fn matchmaker_queue_preserves_fifo_fairness_and_deterministic_digests() {
    let build_queue = || {
        let mut q = MatchmakerQueue::default();
        for i in 0..8u32 {
            let entry = QueueEntry::new(
                format!("p{i}"),
                3,
                1500,
                MatchFormat::Commander,
                ["no-mass-ld"],
                true,
            )
            .expect("entry");
            q.enqueue(entry).expect("enqueue");
            q.advance_ticks(1);
        }
        let digest = q.digest_fnv1a64();
        let json = q.to_json().expect("serialize");
        let back = MatchmakerQueue::from_json(&json).expect("deserialize");
        assert_eq!(back.digest_fnv1a64(), digest);
        let pods = q.match_pods();
        assert_eq!(pods.len(), 2);
        (pods, digest)
    };

    let (pods_a, digest_a) = build_queue();
    let (pods_b, digest_b) = build_queue();
    assert_eq!(digest_a, digest_b);
    assert_eq!(pods_a, pods_b);
    // Longest-waiting players (p0..=p3) are matched before newer arrivals (p4..=p7).
    let first_pod: Vec<&str> = pods_a[0]
        .players
        .iter()
        .map(|e| e.player_id.as_str())
        .collect();
    for expected in ["p0", "p1", "p2", "p3"] {
        assert!(
            first_pod.contains(&expected),
            "missing {expected} in first pod"
        );
    }
}
