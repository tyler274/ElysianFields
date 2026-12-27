use ef_match_stats_profile_ux::{
    CommanderMatchHistoryRing, DEFAULT_POD_K_FACTOR, DEFAULT_POD_RATING, HistoryRingError,
    MAX_ELO_DELTA, MAX_HISTORY_RING_LEN, MAX_POD_RATING, MIN_HISTORY_RING_LEN, MIN_POD_RATING,
    apply_bounded_elo_update_pure, clamp_history_ring_capacity, is_rating_in_bounds_pure,
    win_rate_bps_safe_pure,
};

#[test]
fn elo_updates_clamp_safely_and_win_rate_handles_zero_games() {
    let (up, d_up) = apply_bounded_elo_update_pure(
        DEFAULT_POD_RATING,
        DEFAULT_POD_RATING,
        true,
        DEFAULT_POD_K_FACTOR,
    );
    let (down, d_down) = apply_bounded_elo_update_pure(
        DEFAULT_POD_RATING,
        DEFAULT_POD_RATING,
        false,
        DEFAULT_POD_K_FACTOR,
    );
    assert!(up > DEFAULT_POD_RATING && d_up > 0 && d_up <= MAX_ELO_DELTA);
    assert!(down < DEFAULT_POD_RATING && (-MAX_ELO_DELTA..0).contains(&d_down));

    let (hi, _) = apply_bounded_elo_update_pure(u32::MAX, MIN_POD_RATING, true, u16::MAX);
    let (lo, _) = apply_bounded_elo_update_pure(0, MAX_POD_RATING, false, u16::MAX);
    assert!(is_rating_in_bounds_pure(hi));
    assert!(is_rating_in_bounds_pure(lo));

    assert_eq!(win_rate_bps_safe_pure(0, 0), 0);
    assert_eq!(win_rate_bps_safe_pure(5, 0), 0);
    assert_eq!(win_rate_bps_safe_pure(10, 4), 10_000);
    assert_eq!(win_rate_bps_safe_pure(1, 4), 2_500);
}

#[test]
fn history_ring_enforces_capacity_evicts_oldest_and_validates_entries() {
    assert_eq!(clamp_history_ring_capacity(0), MIN_HISTORY_RING_LEN);
    assert_eq!(clamp_history_ring_capacity(999), MAX_HISTORY_RING_LEN);

    let mut ring = CommanderMatchHistoryRing::new(3, DEFAULT_POD_RATING);
    assert_eq!(ring.lifetime_win_rate_bps(), 0);
    assert_eq!(ring.recent_win_rate_bps(), 0);
    assert_eq!(
        ring.record_match(1, 1, 1, DEFAULT_POD_RATING),
        Err(HistoryRingError::InvalidPodSize { pod_size: 1 })
    );
    assert_eq!(
        ring.record_match(1, 4, 5, DEFAULT_POD_RATING),
        Err(HistoryRingError::InvalidPlacement {
            placement: 5,
            pod_size: 4
        })
    );

    ring.record_match(10, 4, 1, DEFAULT_POD_RATING)
        .expect("m10");
    ring.record_match(11, 4, 2, DEFAULT_POD_RATING)
        .expect("m11");
    ring.record_match(12, 4, 3, DEFAULT_POD_RATING)
        .expect("m12");
    ring.record_match(13, 4, 1, DEFAULT_POD_RATING)
        .expect("m13");

    assert_eq!(ring.len(), 3);
    let ids: Vec<u64> = ring.iter().map(|e| e.match_id).collect();
    assert_eq!(ids, vec![11, 12, 13]);
    assert_eq!(ring.lifetime_win_rate_bps(), 5_000);
    assert_eq!(ring.recent_win_rate_bps(), 3_333);
    assert_ne!(ring.digest(), 0);
}
