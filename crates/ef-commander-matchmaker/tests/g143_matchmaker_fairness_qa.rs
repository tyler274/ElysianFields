#![forbid(unsafe_code)]

use ef_commander_matchmaker::{
    MAX_SEGREGATED_QUEUE_CAPACITY, PodAnteMode, PodSegregationKey, PodVisibilityPolicy,
    SegregatedPodQueue, SegregatedQueueTicket, SegregationQueueError, age_wait_ticks_pure,
    compute_pod_bracket_spread_pure, keys_match_pure, showcase_commander_matchmaker,
    showcase_commander_matchmaker_json,
};

#[test]
fn g143_segregation_isolates_ante_visibility_and_override_digests() {
    let base = PodSegregationKey::standard_closed();
    let ante = PodSegregationKey {
        ante_mode: PodAnteMode::AnteEnabled,
        ..base
    };
    let open = PodSegregationKey {
        visibility: PodVisibilityPolicy::Open,
        ..base
    };
    let overridden = PodSegregationKey {
        override_digest: 0x1234,
        ..base
    };

    assert!(keys_match_pure(base, base));
    assert!(!keys_match_pure(base, ante));
    assert!(!keys_match_pure(base, open));
    assert!(!keys_match_pure(base, overridden));
    assert_eq!(age_wait_ticks_pure(u64::MAX - 2, 10), u64::MAX);
    assert_eq!(compute_pod_bracket_spread_pure([2, 4, 3, 2]), (2, 4, 2));

    let mut q = SegregatedPodQueue::new();
    // 3 base + 3 ante + 3 open must NEVER mix into any pod.
    for i in 0..3u64 {
        q.enqueue(SegregatedQueueTicket {
            player_id: i,
            bracket: 3,
            wait_ticks: 10,
            key: base,
        })
        .expect("base");
        q.enqueue(SegregatedQueueTicket {
            player_id: 10 + i,
            bracket: 3,
            wait_ticks: 10,
            key: ante,
        })
        .expect("ante");
        q.enqueue(SegregatedQueueTicket {
            player_id: 20 + i,
            bracket: 3,
            wait_ticks: 10,
            key: open,
        })
        .expect("open");
    }
    assert!(q.form_segregated_pods(4).is_empty());

    // Adding the 4th base player forms exactly one pod with identical key and spread 0.
    q.enqueue(SegregatedQueueTicket {
        player_id: 3,
        bracket: 3,
        wait_ticks: 5,
        key: base,
    })
    .expect("base 4");
    q.advance_wait_ticks(1);
    let pods = q.form_segregated_pods(1);
    assert_eq!(pods.len(), 1);
    assert_eq!(pods[0].key, base);
    assert_eq!(pods[0].player_ids, [0, 1, 2, 3]);
    assert_eq!(pods[0].bracket_spread, 0);
    assert!(pods[0].within_spread_cap);
    assert_eq!(pods[0].pod_digest.len(), 16);
    assert_eq!(q.len(), 6);
}

#[test]
fn g143_queue_validation_duplicates_bracket_bounds_and_capacity() {
    let key = PodSegregationKey::standard_closed();
    let mut q = SegregatedPodQueue::new();
    assert!(matches!(
        q.enqueue(SegregatedQueueTicket {
            player_id: 1,
            bracket: 0,
            wait_ticks: 0,
            key,
        }),
        Err(SegregationQueueError::InvalidBracket { .. })
    ));
    assert!(matches!(
        q.enqueue(SegregatedQueueTicket {
            player_id: 1,
            bracket: 6,
            wait_ticks: 0,
            key,
        }),
        Err(SegregationQueueError::InvalidBracket { .. })
    ));

    for i in 0..MAX_SEGREGATED_QUEUE_CAPACITY {
        q.enqueue(SegregatedQueueTicket {
            player_id: i as u64,
            bracket: ((i % 5) + 1) as u8,
            wait_ticks: 0,
            key,
        })
        .expect("within capacity");
    }
    assert!(matches!(
        q.enqueue(SegregatedQueueTicket {
            player_id: 9999,
            bracket: 3,
            wait_ticks: 0,
            key,
        }),
        Err(SegregationQueueError::QueueFull { .. })
    ));
}

#[test]
fn g143_matchmaker_showcase_deterministic_and_ascii() {
    let s1 = showcase_commander_matchmaker();
    let s2 = showcase_commander_matchmaker();
    assert_eq!(s1, s2);
    let j1 = showcase_commander_matchmaker_json();
    let j2 = showcase_commander_matchmaker_json();
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
    assert!(!j1.is_empty());
}
