#![forbid(unsafe_code)]

use ef_match_stats_profile_ux::{
    CommanderMatchHistoryRing, DEFAULT_POD_K_FACTOR, DEFAULT_POD_RATING, HistoryRingError,
    MAX_ELO_DELTA, MAX_HISTORY_RING_LEN, MAX_POD_K_FACTOR, MAX_POD_RATING, MIN_HISTORY_RING_LEN,
    MIN_POD_RATING, MatchMode, PlayerProfileV1, ReplayRef, apply_bounded_elo_update_pure,
    clamp_history_ring_capacity, compute_elo_delta_pure, is_rating_in_bounds_pure,
    showcase_match_stats_profile, win_rate_bps_safe_pure,
};

#[test]
fn elo_bounds_win_rate_safety_and_history_ring_eviction_invariants() {
    assert_eq!(clamp_history_ring_capacity(0), MIN_HISTORY_RING_LEN);
    assert_eq!(
        clamp_history_ring_capacity(usize::MAX),
        MAX_HISTORY_RING_LEN
    );

    assert_eq!(win_rate_bps_safe_pure(0, 0), 0);
    assert_eq!(win_rate_bps_safe_pure(10, 0), 0);
    assert_eq!(win_rate_bps_safe_pure(120, 100), 10_000);
    assert_eq!(win_rate_bps_safe_pure(1, 4), 2_500);

    for &(rating, opp, won, k) in &[
        (0u32, u32::MAX, true, u16::MAX),
        (u32::MAX, 0, false, u16::MAX),
        (
            DEFAULT_POD_RATING,
            DEFAULT_POD_RATING,
            true,
            DEFAULT_POD_K_FACTOR,
        ),
        (MIN_POD_RATING, MAX_POD_RATING, false, MAX_POD_K_FACTOR),
        (MAX_POD_RATING, MIN_POD_RATING, true, MAX_POD_K_FACTOR),
    ] {
        let delta = compute_elo_delta_pure(rating, opp, won, k);
        assert!((-MAX_ELO_DELTA..=MAX_ELO_DELTA).contains(&delta));
        let (next, applied) = apply_bounded_elo_update_pure(rating, opp, won, k);
        assert!(is_rating_in_bounds_pure(next));
        assert_eq!(applied, delta);
    }

    let mut ring = CommanderMatchHistoryRing::new(2, DEFAULT_POD_RATING);
    assert_eq!(ring.lifetime_win_rate_bps(), 0);
    assert!(ring.is_empty());

    assert_eq!(
        ring.record_match(1, 1, 1, 1_500),
        Err(HistoryRingError::InvalidPodSize { pod_size: 1 })
    );
    assert_eq!(
        ring.record_match(1, 5, 1, 1_500),
        Err(HistoryRingError::InvalidPodSize { pod_size: 5 })
    );
    assert_eq!(
        ring.record_match(1, 4, 0, 1_500),
        Err(HistoryRingError::InvalidPlacement {
            placement: 0,
            pod_size: 4,
        })
    );
    assert_eq!(
        ring.record_match(1, 4, 5, 1_500),
        Err(HistoryRingError::InvalidPlacement {
            placement: 5,
            pod_size: 4,
        })
    );

    let _ = ring
        .record_match(10, 4, 1, 1_500)
        .expect("match 10 records");
    let _ = ring
        .record_match(20, 4, 2, 1_500)
        .expect("match 20 records");
    let _ = ring
        .record_match(30, 4, 1, 1_500)
        .expect("match 30 evicts 10");
    assert_eq!(ring.len(), 2);
    let ids: Vec<u64> = ring.iter().map(|e| e.match_id).collect();
    assert_eq!(ids, vec![20, 30]);
    assert_eq!(ring.recent_win_rate_bps(), 5_000);
    assert_eq!(ring.digest(), ring.digest());
}

#[test]
fn profile_replay_validation_digest_tamper_rejection_and_showcase_determinism() {
    assert!(matches!(
        ReplayRef::new("", "deadbeef"),
        r if r.launcher_link.is_empty()
    ));

    let profile = PlayerProfileV1::new("p1", "Trailblazer", "Yorion, Sky Nomad", 3);
    let json = profile.to_json_verified().expect("serialize profile");
    let loaded = PlayerProfileV1::from_json_verified(&json).expect("reload profile");
    assert_eq!(loaded.player_id, "p1");
    assert_eq!(loaded.display_name, "Trailblazer");
    assert!(MatchMode::Commander4p.as_tag().is_ascii());

    // Tampered display_name breaks persisted checksum and fails closed.
    let tampered = json.replace("Trailblazer", "TamperedOne");
    assert!(PlayerProfileV1::from_json_verified(&tampered).is_err());

    // Malformed JSON fails closed.
    assert!(PlayerProfileV1::from_json_verified("{broken").is_err());

    let s1 = showcase_match_stats_profile();
    let s2 = showcase_match_stats_profile();
    assert_eq!(s1, s2);
    assert!(s1.digest_fnv1a != 0);
}
