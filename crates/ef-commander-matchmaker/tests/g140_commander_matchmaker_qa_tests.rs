#![forbid(unsafe_code)]

use ef_commander_matchmaker::{
    DEFAULT_MAX_BRACKET_SPREAD, MAX_BRACKET, MAX_SEGREGATED_QUEUE_CAPACITY, MIN_BRACKET,
    MatchFormat, MatchmakerConfig, MatchmakerError, MatchmakerQueue, MatchmakerShowcase,
    POD_SEGREGATION_KANI_HARNESS_COUNT, PodAnteMode, PodSegregationKey, PodVisibilityPolicy,
    QueueEntry, SegregatedPodQueue, SegregatedQueueTicket, SegregationQueueError,
    age_wait_ticks_pure, compute_pod_bracket_spread_pure, showcase_commander_matchmaker,
    showcase_commander_matchmaker_json,
};

#[test]
fn bracket_matching_bounds_elo_spread_and_pod_size_conservation() {
    const {
        assert!(MIN_BRACKET == 1);
        assert!(MAX_BRACKET == 5);
    }

    assert_eq!(
        QueueEntry::new("   ", 3, 1500, MatchFormat::Commander, ["casual"], false),
        Err(MatchmakerError::EmptyPlayerId)
    );
    assert_eq!(
        QueueEntry::new("p1", 0, 1500, MatchFormat::Commander, ["casual"], false),
        Err(MatchmakerError::InvalidBracket(0))
    );
    assert_eq!(
        QueueEntry::new(
            "p1",
            MAX_BRACKET + 1,
            1500,
            MatchFormat::Commander,
            ["casual"],
            false
        ),
        Err(MatchmakerError::InvalidBracket(MAX_BRACKET + 1))
    );

    let cfg = MatchmakerConfig::default();
    assert!(cfg.validate().is_ok());
    let s0 = cfg.allowed_elo_spread(0);
    let s1 = cfg.allowed_elo_spread(10);
    let s2 = cfg.allowed_elo_spread(100);
    assert!(s0 <= s1 && s1 <= s2);

    let (lo, hi, spread) = compute_pod_bracket_spread_pure([2, 3, 4, 3]);
    assert_eq!((lo, hi, spread), (2, 4, 2));

    let mut q = MatchmakerQueue::new(cfg).expect("valid queue");
    let entries = [
        QueueEntry::new("a", 3, 1500, MatchFormat::Commander, ["casual"], false).expect("a"),
        QueueEntry::new("b", 3, 1510, MatchFormat::Commander, ["casual"], false).expect("b"),
        QueueEntry::new("c", 3, 1520, MatchFormat::Commander, ["casual"], false).expect("c"),
        QueueEntry::new("d", 3, 1505, MatchFormat::Commander, ["casual"], false).expect("d"),
        QueueEntry::new(
            "outlier",
            1,
            1200,
            MatchFormat::Commander,
            ["casual"],
            false,
        )
        .expect("outlier"),
    ];
    let total_enqueued = entries.len();
    for entry in entries {
        q.enqueue(entry).expect("enqueue");
    }
    assert_eq!(q.len(), total_enqueued);

    let pods = q.match_pods();
    assert_eq!(pods.len(), 1);
    assert_eq!(pods[0].players.len(), MatchFormat::Commander.pod_size());
    assert_eq!(pods[0].players.len() + q.len(), total_enqueued);
    assert_eq!(q.entries()[0].player_id, "outlier");
}

#[test]
fn queue_dequeue_cancel_aging_and_segregated_capacity_guards() {
    let mut q = MatchmakerQueue::new(MatchmakerConfig::default()).expect("queue");
    let p1 = QueueEntry::new("p1", 3, 1500, MatchFormat::Commander, ["casual"], false).expect("p1");
    q.enqueue(p1).expect("enqueue p1");
    assert_eq!(q.len(), 1);

    let removed = q.dequeue("p1").expect("cancel p1");
    assert_eq!(removed.player_id, "p1");
    assert!(q.is_empty());
    assert!(q.dequeue("p1").is_err());

    let p2 = QueueEntry::new("p2", 3, 1500, MatchFormat::Commander, ["casual"], false).expect("p2");
    q.enqueue(p2).expect("enqueue p2");
    q.advance_ticks(12);
    assert_eq!(q.entries()[0].wait_ticks, 12);

    assert_eq!(POD_SEGREGATION_KANI_HARNESS_COUNT, 2);
    let std_closed = PodSegregationKey::standard_closed();
    let ante_closed = PodSegregationKey {
        ante_mode: PodAnteMode::AnteEnabled,
        ..std_closed
    };
    let std_open = PodSegregationKey {
        visibility: PodVisibilityPolicy::Open,
        ..std_closed
    };

    let mut seg = SegregatedPodQueue::new();
    for id in 1..=4 {
        seg.enqueue(SegregatedQueueTicket {
            player_id: id,
            bracket: 3,
            wait_ticks: 5,
            key: std_closed,
        })
        .expect("std");
    }
    for id in 10..=12 {
        seg.enqueue(SegregatedQueueTicket {
            player_id: id,
            bracket: 3,
            wait_ticks: 20,
            key: ante_closed,
        })
        .expect("ante");
    }
    seg.enqueue(SegregatedQueueTicket {
        player_id: 20,
        bracket: 3,
        wait_ticks: 30,
        key: std_open,
    })
    .expect("open");

    let pods = seg.form_segregated_pods(DEFAULT_MAX_BRACKET_SPREAD);
    assert_eq!(pods.len(), 1);
    assert_eq!(pods[0].key, std_closed);
    assert_eq!(pods[0].player_ids, [1, 2, 3, 4]);
    assert_eq!(seg.len(), 4);

    let mut full = SegregatedPodQueue::new();
    for id in 0..u64::try_from(MAX_SEGREGATED_QUEUE_CAPACITY).unwrap_or(256) {
        full.enqueue(SegregatedQueueTicket {
            player_id: id,
            bracket: 3,
            wait_ticks: 0,
            key: std_closed,
        })
        .expect("within cap");
    }
    assert!(matches!(
        full.enqueue(SegregatedQueueTicket {
            player_id: 9_999,
            bracket: 3,
            wait_ticks: 0,
            key: std_closed,
        }),
        Err(SegregationQueueError::QueueFull { .. })
    ));

    assert_eq!(age_wait_ticks_pure(100, u64::MAX), u64::MAX);
}

#[test]
fn matchmaker_determinism_json_roundtrip_and_showcase_digest() {
    let build_queue = || {
        let mut q = MatchmakerQueue::new(MatchmakerConfig::default()).expect("queue");
        for (id, elo) in [("s1", 1500), ("s2", 1515), ("s3", 1495), ("s4", 1510)] {
            q.enqueue(
                QueueEntry::new(id, 3, elo, MatchFormat::Commander, ["casual"], false)
                    .expect("entry"),
            )
            .expect("enqueue");
        }
        q.advance_ticks(3);
        q
    };

    let mut qa = build_queue();
    let mut qb = build_queue();
    assert_eq!(qa.digest_fnv1a64(), qb.digest_fnv1a64());
    assert_eq!(qa.digest_hex(), qb.digest_hex());
    assert_ne!(qa.digest_fnv1a64(), 0);

    let json = qa.to_json().expect("serialize queue");
    assert!(json.is_ascii());
    let mut restored = MatchmakerQueue::from_json(&json).expect("deserialize queue");
    assert_eq!(restored.digest_fnv1a64(), qa.digest_fnv1a64());
    assert_eq!(qa.match_pods(), qb.match_pods());
    assert_eq!(restored.match_pods().len(), 1);
    assert!(restored.is_empty());

    let sc_a = showcase_commander_matchmaker();
    let sc_b = showcase_commander_matchmaker();
    assert_eq!(sc_a, sc_b);
    let sc_json_a = showcase_commander_matchmaker_json();
    let sc_json_b = showcase_commander_matchmaker_json();
    assert!(sc_json_a.is_ascii());
    assert_eq!(sc_json_a, sc_json_b);
    let sc_back: MatchmakerShowcase =
        serde_json::from_str(&sc_json_a).expect("deserialize showcase");
    assert_eq!(sc_back, sc_a);
}
