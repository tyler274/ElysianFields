//! Integration QA tests for `ef-match-stats-profile-ux`.
//!
//! Covers match validation guards, win/loss/fair-share/streak aggregations,
//! replay launcher filtering, Elo/MMR bounds and zero-sum pod updates,
//! tamper-detecting FNV-1a JSON persistence, and deterministic digests.
#![forbid(unsafe_code)]

use ef_match_stats_profile_ux::{
    CommanderMatchHistoryRing, DEFAULT_POD_K_FACTOR, DEFAULT_POD_RATING, MAX_ELO_DELTA,
    MAX_POD_K_FACTOR, MAX_POD_RATING, MIN_POD_RATING, MatchMode, MatchRecord, PlayerProfileV1,
    ProfileError, ReplayFilter, ReplayRef, apply_bounded_elo_update_pure, apply_pod_rating_update,
    compute_elo_delta_pure, expected_fair_win_rate_bps, pairwise_expected_bps, rate_bps,
    showcase_match_stats_profile,
};

const VALID_SHA: &str = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";

fn sample_match(match_id: &str, mode: MatchMode, placement: u8, ts: u64) -> MatchRecord {
    MatchRecord {
        match_id: match_id.to_owned(),
        mode,
        deck_id: "deck-alpha".to_owned(),
        commander_name: "Alpha Commander".to_owned(),
        pod_size: 4,
        seat_index: 0,
        placement,
        won: placement == 1,
        turn_ended: 8,
        bracket: 3,
        auto_pass_count: 5,
        opponents: vec!["opp-a".to_owned(), "opp-b".to_owned()],
        replay_ref: ReplayRef::new(format!("ef://replay/{match_id}.efreplay"), VALID_SHA),
        timestamp_epoch_s: ts,
    }
}

#[test]
fn match_record_validation_rejects_every_malformed_field_and_duplicates() {
    let mut profile = PlayerProfileV1::new("p-1", "Stelle", "Alpha Commander", 3);

    let mut bad = sample_match("m-empty-id", MatchMode::Commander4p, 1, 100);
    bad.match_id = "  ".to_owned();
    assert!(matches!(
        profile.record_match(bad),
        Err(ProfileError::EmptyMatchId)
    ));

    let mut bad = sample_match("m-empty-deck", MatchMode::Commander4p, 1, 100);
    bad.deck_id = String::new();
    assert!(matches!(
        profile.record_match(bad),
        Err(ProfileError::EmptyDeckId)
    ));

    let mut bad = sample_match("m-zero-pod", MatchMode::Commander4p, 1, 100);
    bad.pod_size = 0;
    assert!(matches!(
        profile.record_match(bad),
        Err(ProfileError::InvalidPodSize(0))
    ));

    let mut bad = sample_match("m-bad-seat", MatchMode::Commander4p, 1, 100);
    bad.seat_index = 4;
    assert!(matches!(
        profile.record_match(bad),
        Err(ProfileError::InvalidSeatIndex {
            seat_index: 4,
            pod_size: 4
        })
    ));

    let mut bad = sample_match("m-place-0", MatchMode::Commander4p, 1, 100);
    bad.placement = 0;
    assert!(matches!(
        profile.record_match(bad),
        Err(ProfileError::InvalidPlacement {
            placement: 0,
            pod_size: 4
        })
    ));

    let mut bad = sample_match("m-place-5", MatchMode::Commander4p, 1, 100);
    bad.placement = 5;
    assert!(matches!(
        profile.record_match(bad),
        Err(ProfileError::InvalidPlacement {
            placement: 5,
            pod_size: 4
        })
    ));

    let mut bad = sample_match("m-mismatch", MatchMode::Commander4p, 2, 100);
    bad.won = true;
    assert!(matches!(
        profile.record_match(bad),
        Err(ProfileError::PlacementWinMismatch {
            placement: 2,
            won: true
        })
    ));

    let mut bad = sample_match("m-bad-link", MatchMode::Commander4p, 1, 100);
    bad.replay_ref = ReplayRef::new("ef://replay/missing_ext", VALID_SHA);
    assert!(matches!(
        profile.record_match(bad),
        Err(ProfileError::InvalidReplayRef(_))
    ));

    let mut bad = sample_match("m-bad-sha", MatchMode::Commander4p, 1, 100);
    bad.replay_ref = ReplayRef::new("ef://replay/m.efreplay", "zzzz");
    assert!(matches!(
        profile.record_match(bad),
        Err(ProfileError::InvalidReplayRef(_))
    ));

    let ok = sample_match("m-ok", MatchMode::Commander4p, 1, 100);
    profile.record_match(ok.clone()).expect("first insert");
    assert!(matches!(
        profile.record_match(ok),
        Err(ProfileError::DuplicateMatchId(_))
    ));
    assert_eq!(profile.total_matches, 1);
}

#[test]
fn win_loss_aggregation_fair_share_streaks_and_filtering_hold() {
    assert_eq!(expected_fair_win_rate_bps(0), 0);
    assert_eq!(expected_fair_win_rate_bps(2), 5_000);
    assert_eq!(expected_fair_win_rate_bps(4), 2_500);
    assert_eq!(rate_bps(0, 0), 0);
    assert_eq!(rate_bps(3, 4), 7_500);

    let mut profile = PlayerProfileV1::new("p-2", "Astraea", "Alpha Commander", 3);
    // Insert out of timestamp order to verify chronological streak calculation.
    profile
        .record_match(sample_match("m-3", MatchMode::Commander4p, 1, 300))
        .expect("m-3");
    profile
        .record_match(sample_match("m-1", MatchMode::Commander4p, 1, 100))
        .expect("m-1");
    profile
        .record_match(sample_match("m-2", MatchMode::Commander4p, 2, 200))
        .expect("m-2");

    let mut m4 = sample_match("m-4", MatchMode::Commander4p, 1, 400);
    m4.deck_id = "deck-beta".to_owned();
    m4.commander_name = "Beta Commander".to_owned();
    m4.opponents = vec!["opp-c".to_owned()];
    profile.record_match(m4).expect("m-4");

    let mut m5 = sample_match("m-5", MatchMode::Standard, 1, 500);
    m5.pod_size = 2;
    m5.deck_id = "deck-std".to_owned();
    m5.commander_name = "None".to_owned();
    m5.opponents = vec!["opp-a".to_owned()];
    profile.record_match(m5).expect("m-5");

    let summary_all = profile.summary(None);
    assert_eq!(summary_all.total_matches, 5);
    assert_eq!(
        summary_all.wins + summary_all.losses,
        summary_all.total_matches
    );
    assert_eq!(summary_all.wins, 4);
    assert_eq!(summary_all.losses, 1);
    assert_eq!(summary_all.current_win_streak, 3);
    assert_eq!(summary_all.best_win_streak, 3);
    assert_eq!(summary_all.win_rate_bps, 8_000);

    let summary_cmd = profile.summary(Some(MatchMode::Commander4p));
    assert_eq!(summary_cmd.total_matches, 4);
    assert_eq!(summary_cmd.expected_fair_win_rate_bps, 2_500);
    assert_eq!(summary_cmd.delta_vs_fair_bps, 5_000);

    let decks = profile.deck_stats(Some(MatchMode::Commander4p));
    assert_eq!(decks.len(), 2);
    assert_eq!(decks[0].deck_id, "deck-alpha");
    assert_eq!(decks[1].deck_id, "deck-beta");

    let board = profile.commander_leaderboard(Some(MatchMode::Commander4p));
    assert_eq!(board.len(), 2);
    assert_eq!(board[0].rank, 1);
    assert_eq!(board[0].commander_name, "Beta Commander");
    assert_eq!(board[1].rank, 2);
    assert_eq!(board[1].commander_name, "Alpha Commander");

    let h2h = profile.head_to_head_ledger(None);
    assert_eq!(h2h[0].opponent_id, "opp-a");
    assert_eq!(h2h[0].matches, 4);
    assert_eq!(h2h[0].wins + h2h[0].losses, h2h[0].matches);
    assert_eq!(h2h[0].last_played_epoch_s, 500);

    let filtered = profile.replay_launcher_entries(&ReplayFilter {
        mode: Some(MatchMode::Commander4p),
        deck_id: Some("deck-alpha".to_owned()),
        commander_name: Some("Alpha Commander".to_owned()),
        won_only: true,
        opponent_id: Some("opp-b".to_owned()),
    });
    assert_eq!(filtered.len(), 2);
    assert_eq!(filtered[0].match_id, "m-3");
    assert_eq!(filtered[1].match_id, "m-1");
}

#[test]
fn elo_and_pod_rating_bounds_zero_sum_and_extreme_clamping_hold() {
    for (a, b) in [
        (0_u32, u32::MAX),
        (MIN_POD_RATING, MAX_POD_RATING),
        (DEFAULT_POD_RATING, DEFAULT_POD_RATING),
    ] {
        assert_eq!(
            pairwise_expected_bps(a, b) + pairwise_expected_bps(b, a),
            10_000
        );
    }

    let delta_hi = compute_elo_delta_pure(MIN_POD_RATING, MAX_POD_RATING, true, u16::MAX);
    let delta_lo = compute_elo_delta_pure(MAX_POD_RATING, MIN_POD_RATING, false, u16::MAX);
    assert!(delta_hi > 0 && delta_hi <= MAX_ELO_DELTA);
    assert!((-MAX_ELO_DELTA..0).contains(&delta_lo));

    let (r_max, _) =
        apply_bounded_elo_update_pure(u32::MAX, MIN_POD_RATING, true, MAX_POD_K_FACTOR);
    let (r_min, _) = apply_bounded_elo_update_pure(0, MAX_POD_RATING, false, MAX_POD_K_FACTOR);
    assert_eq!(r_max, MAX_POD_RATING);
    assert_eq!(r_min, MIN_POD_RATING);

    for placements in [[1, 1, 1, 1], [4, 3, 2, 1], [1, 2, 3, 4], [2, 1, 2, 4]] {
        let update = apply_pod_rating_update([1_200, 1_500, 900, 2_100], placements, u16::MAX);
        assert_eq!(update.k_factor, MAX_POD_K_FACTOR);
        assert_eq!(update.raw_deltas.iter().sum::<i32>(), 0);
        for rating in update.new_ratings {
            assert!((MIN_POD_RATING..=MAX_POD_RATING).contains(&rating));
        }
    }
}

#[test]
fn tamper_detecting_json_roundtrip_and_deterministic_digests_hold() {
    let p1 = showcase_match_stats_profile();
    let p2 = showcase_match_stats_profile();
    assert_eq!(p1.digest_fnv1a, p2.digest_fnv1a);

    let json1 = p1.to_json_verified().expect("serialize verified 1");
    let json2 = p2.to_json_verified().expect("serialize verified 2");
    assert_eq!(json1, json2);
    assert!(json1.is_ascii());

    let parsed = PlayerProfileV1::from_json_verified(&json1).expect("parse verified");
    assert_eq!(parsed, p1);

    let mut tampered_digest = p1.clone();
    tampered_digest.display_name = "Tampered".to_owned();
    let bad_digest_json = serde_json::to_string(&tampered_digest).expect("encode");
    assert!(matches!(
        PlayerProfileV1::from_json_verified(&bad_digest_json),
        Err(ProfileError::DigestMismatch { .. })
    ));

    let mut tampered_count = p1.clone();
    tampered_count.total_matches = tampered_count.total_matches.saturating_add(1);
    let bad_count_json = serde_json::to_string(&tampered_count).expect("encode");
    assert!(matches!(
        PlayerProfileV1::from_json_verified(&bad_count_json),
        Err(ProfileError::TotalMatchesMismatch { .. })
    ));

    let mut dup_profile = p1.clone();
    dup_profile.match_history.push(p1.match_history[0].clone());
    dup_profile.refresh_digest();
    let dup_json = serde_json::to_string(&dup_profile).expect("encode");
    assert!(matches!(
        PlayerProfileV1::from_json_verified(&dup_json),
        Err(ProfileError::DuplicateMatchId(_))
    ));

    let mut ring_a = CommanderMatchHistoryRing::new(4, DEFAULT_POD_RATING);
    let mut ring_b = CommanderMatchHistoryRing::new(4, DEFAULT_POD_RATING);
    for (id, place) in [(1, 1), (2, 3), (3, 2), (4, 1), (5, 4)] {
        let _ = ring_a
            .record_match(id, 4, place, DEFAULT_POD_RATING)
            .expect("ring a");
        let _ = ring_b
            .record_match(id, 4, place, DEFAULT_POD_RATING)
            .expect("ring b");
    }
    assert_eq!(ring_a.digest(), ring_b.digest());
    assert_eq!(ring_a.capacity(), 4);
    assert_eq!(ring_a.len(), 4);
    const { assert!(DEFAULT_POD_K_FACTOR <= MAX_POD_K_FACTOR) };
    let ring_json = serde_json::to_string(&ring_a).expect("serialize ring");
    let ring_back: CommanderMatchHistoryRing =
        serde_json::from_str(&ring_json).expect("deserialize ring");
    assert_eq!(ring_back, ring_a);
    assert_eq!(ring_back.digest(), ring_a.digest());
}
