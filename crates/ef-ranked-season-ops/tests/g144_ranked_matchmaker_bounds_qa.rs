#![forbid(unsafe_code)]

//! G144 QA suite verifying non-negative monotonic matchmaking bands, overflow
//! safety under extreme wait times, and Glicko-2 floor/ceiling invariants in
//! `ef-ranked-season-ops`.

use std::collections::BTreeSet;

use ef_ranked_season_ops::{
    Glicko2Profile, MatchOutcome, MatchRejectionReason, MatchmakerConfig, MatchmakerQueue,
    PodPlacementEntry, QueueEntry, QueueFormat, RatingConfig, RegionCode,
    apply_rd_inactivity_decay, effective_latency_cap_ms, effective_rating_band, update_1v1,
    update_commander_pod,
};

fn ticket(id: &str, rating: i32) -> QueueEntry {
    QueueEntry {
        player_id: id.to_owned(),
        party_id: None,
        party_size: 1,
        rating,
        rd: 120,
        region: RegionCode::NaEast,
        ping_ms: 40,
        wait_secs: 0,
        format: QueueFormat::Standard1v1,
        recent_opponents: BTreeSet::new(),
    }
}

#[test]
fn negative_matchmaker_config_cannot_invert_rating_band_or_overflow() {
    let neg_cfg = MatchmakerConfig {
        initial_rating_band: -100,
        band_widen_per_step: -50,
        widen_interval_secs: 0,
        max_rating_band: -20,
        ..MatchmakerConfig::default()
    };
    assert_eq!(effective_rating_band(0, &neg_cfg), 0);
    assert_eq!(effective_rating_band(u32::MAX, &neg_cfg), 0);

    let queue = MatchmakerQueue::new(neg_cfg);
    let a = ticket("alice", 1500);
    let b = ticket("bob", 1550);
    assert_eq!(
        queue.check_pair_compatibility(&a, &b),
        Err(MatchRejectionReason::RatingBandExceeded)
    );

    let extreme_cfg = MatchmakerConfig {
        widen_interval_secs: 0,
        max_rating_band: 600,
        max_latency_ms: 180,
        ..MatchmakerConfig::default()
    };
    assert_eq!(effective_rating_band(u32::MAX, &extreme_cfg), 600);
    assert_eq!(effective_latency_cap_ms(u32::MAX, &extreme_cfg), 180);
}

#[test]
fn rating_updates_and_pod_conservation_stay_clamped_under_extremes() {
    let cfg = RatingConfig::default();
    let mut a =
        Glicko2Profile::with_values(i32::MIN, u32::MAX, u32::MAX, i32::MIN, &cfg).expect("a");
    let mut b = Glicko2Profile::with_values(i32::MAX, 0, 0, cfg.rating_floor, &cfg).expect("b");

    let pair = update_1v1(&mut a, &mut b, MatchOutcome::Loss, &cfg).expect("1v1 update");
    assert!(pair.player_a.new_rating >= cfg.rating_floor);
    assert!(pair.player_b.new_rating <= cfg.rating_ceiling);
    assert!(pair.player_a.floor_clamped);

    let decay = apply_rd_inactivity_decay(&mut a, u32::MAX, &cfg).expect("rd decay");
    assert!(decay.new_rd >= cfg.min_rd && decay.new_rd <= cfg.max_rd);

    let mut pod = vec![
        PodPlacementEntry {
            player_id: "p1".to_owned(),
            profile: a.clone(),
            placement: 1,
        },
        PodPlacementEntry {
            player_id: "p2".to_owned(),
            profile: b.clone(),
            placement: 2,
        },
        PodPlacementEntry {
            player_id: "p3".to_owned(),
            profile: Glicko2Profile::new(),
            placement: 3,
        },
        PodPlacementEntry {
            player_id: "p4".to_owned(),
            profile: Glicko2Profile::new(),
            placement: 4,
        },
    ];
    let batch = update_commander_pod(&mut pod, &cfg).expect("4p pod");
    assert!(batch.conservation_verified);
    assert_eq!(batch.zero_sum_placement_total, 0);
}
