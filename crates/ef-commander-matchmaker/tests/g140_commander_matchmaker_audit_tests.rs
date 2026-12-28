#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_commander_matchmaker::{
    EloConfig, MatchFormat, MatchOutcomeScore, MatchmakerConfig, MatchmakerError, MatchmakerQueue,
    QueueEntry, SeasonDecayConfig, SeasonLeaderboard, expected_score_bps,
};

fn make_entry(id: &str, bracket: u8, elo: i32) -> QueueEntry {
    QueueEntry {
        player_id: id.to_owned(),
        format: MatchFormat::Commander,
        bracket,
        elo,
        rule0_tags: BTreeSet::from(["casual".to_owned()]),
        wait_ticks: 0,
        allow_adjacent_bracket: false,
    }
}

#[test]
fn leaderboard_handles_extreme_elo_without_overflow_or_sign_flip() {
    assert_eq!(expected_score_bps(i32::MIN), 9_990);
    assert_eq!(expected_score_bps(i32::MAX), 10);
    assert_eq!(expected_score_bps(400) + expected_score_bps(-400), 10_000);

    let mut board = SeasonLeaderboard::new("Extreme Season", EloConfig::default()).expect("board");
    board
        .register_player("high", Some(i32::MAX))
        .expect("reg high");
    board.register_player("low", Some(-10)).expect("reg low");

    // Previously panicked in debug or wrapped negative in release on i32::MAX - (-10).
    let updates = board
        .record_duel("high", "low", MatchOutcomeScore::Win)
        .expect("record extreme duel");
    assert_eq!(updates.len(), 2);
    let high = updates
        .iter()
        .find(|u| u.player_id == "high")
        .expect("high");
    let low = updates.iter().find(|u| u.player_id == "low").expect("low");
    // Expected win for huge favorite grants ~0 rating points, never a giant upset swing.
    assert!(high.delta.abs() <= 2, "unexpected delta: {}", high.delta);
    assert!(low.delta.abs() <= 2, "unexpected delta: {}", low.delta);
    assert_eq!(high.delta + low.delta, 0);

    // Season transition decay handles extreme bounds safely.
    let summary = board.advance_season(
        "Next Season",
        &SeasonDecayConfig {
            soft_reset_anchor: 1_500,
            compression_bps: 0,
            inactivity_decay: 50,
            decay_floor: i32::MIN,
        },
    );
    assert_eq!(summary.players_processed, 2);
    assert_eq!(board.get("high").expect("high").season_games, 0);
}

#[test]
fn queue_rejects_empty_and_duplicate_ids_and_matches_fair_pod() {
    let mut queue = MatchmakerQueue::new(MatchmakerConfig::default()).expect("queue");
    assert_eq!(
        queue.enqueue(make_entry("", 3, 1_500)),
        Err(MatchmakerError::EmptyPlayerId)
    );
    assert_eq!(
        queue.enqueue(make_entry("   ", 3, 1_500)),
        Err(MatchmakerError::EmptyPlayerId)
    );

    queue.enqueue(make_entry("p1", 3, 1_500)).expect("p1");
    assert_eq!(
        queue.enqueue(make_entry("p1", 3, 1_500)),
        Err(MatchmakerError::DuplicatePlayer("p1".to_owned()))
    );
    queue.enqueue(make_entry("p2", 3, 1_510)).expect("p2");
    queue.enqueue(make_entry("p3", 3, 1_520)).expect("p3");
    queue.enqueue(make_entry("p4", 3, 1_530)).expect("p4");

    let pods = queue.match_pods();
    assert_eq!(pods.len(), 1);
    assert_eq!(pods[0].players.len(), 4);
    assert_eq!(pods[0].anchor_bracket, 3);
    assert!(queue.is_empty());

    assert_eq!(
        queue.dequeue("missing"),
        Err(MatchmakerError::UnknownPlayer("missing".to_owned()))
    );
}
