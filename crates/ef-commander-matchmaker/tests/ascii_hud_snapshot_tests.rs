#![forbid(unsafe_code)]

use ef_commander_matchmaker::{
    MatchFormat, MatchmakerQueue, MatchmakerSnapshot, QueueEntry, SeasonLeaderboard, SeasonTier,
    TournamentBracketEngine, TournamentFormat, fnv1a_64_hex, showcase_commander_matchmaker,
    showcase_commander_matchmaker_json,
};

fn assert_ascii_safe(label: &str, text: &str) {
    assert!(
        text.is_ascii(),
        "{label} must be pure ASCII for Bevy default_font (got {text:?})"
    );
}

#[test]
fn matchmaker_labels_and_showcase_json_are_ascii_safe() {
    for elo in [900, 1250, 1450, 1650, 1850, 2100] {
        let tier = SeasonTier::from_elo(elo);
        assert_ascii_safe("SeasonTier::label", tier.label());
        assert!(!tier.label().is_empty());
    }

    let showcase = showcase_commander_matchmaker();
    let json = showcase_commander_matchmaker_json();
    assert_ascii_safe("showcase_commander_matchmaker_json", &json);

    for pod in &showcase.matched_pods {
        assert_ascii_safe("matched_pod.pod_id", &pod.pod_id);
        for player in &pod.players {
            assert_ascii_safe("matched_pod.player_id", &player.player_id);
            for tag in &player.rule0_tags {
                assert_ascii_safe("matched_pod.rule0_tag", tag);
            }
        }
    }
    for row in &showcase.top_players {
        assert_ascii_safe("leaderboard.player_id", &row.player_id);
        assert_ascii_safe("leaderboard.tier", row.tier.label());
    }
    assert_ascii_safe(
        "season_transition.ended_season",
        &showcase.season_transition.ended_season,
    );
    assert_ascii_safe(
        "season_transition.started_season",
        &showcase.season_transition.started_season,
    );
}

#[test]
fn matchmaker_showcase_and_snapshot_are_deterministic() {
    let s1 = showcase_commander_matchmaker();
    let s2 = showcase_commander_matchmaker();
    assert_eq!(s1, s2);
    assert_eq!(s1.digest_hex.len(), 16);

    let mut payload = s1.clone();
    payload.digest_hex.clear();
    let canonical = serde_json::to_string(&payload).expect("serialize showcase payload");
    assert_eq!(s1.digest_hex, fnv1a_64_hex(canonical.as_bytes()));

    let mut queue = MatchmakerQueue::default();
    queue
        .enqueue(
            QueueEntry::new(
                "alisa",
                3,
                1520,
                MatchFormat::Commander,
                ["no-mass-ld"],
                true,
            )
            .expect("valid entry"),
        )
        .expect("enqueue");
    let mut tournament = TournamentBracketEngine::new("snap-det", TournamentFormat::SwissBo3);
    tournament.register_player("alisa", 1520).expect("reg a");
    tournament.register_player("bram", 1500).expect("reg b");
    let _ = tournament.pair_next_swiss_round().expect("pair r1");
    let mut leaderboard = SeasonLeaderboard::default();
    leaderboard
        .register_player("alisa", Some(1520))
        .expect("lb a");
    leaderboard
        .register_player("bram", Some(1500))
        .expect("lb b");

    let snap = MatchmakerSnapshot {
        queue,
        tournament,
        leaderboard,
    };
    let snap_json = snap.to_json().expect("snapshot json");
    assert_ascii_safe("MatchmakerSnapshot::to_json", &snap_json);
    let roundtrip = MatchmakerSnapshot::from_json(&snap_json).expect("roundtrip");
    assert_eq!(snap, roundtrip);
    assert_eq!(snap.digest_hex(), roundtrip.digest_hex());
    assert_eq!(snap.to_json().expect("re-serialize"), snap_json);
}
