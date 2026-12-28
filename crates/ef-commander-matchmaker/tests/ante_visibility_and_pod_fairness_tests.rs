//! Integration tests for strict Ante/visibility/override pod segregation and aging fairness.

use ef_commander_matchmaker::{
    DEFAULT_MAX_BRACKET_SPREAD, MAX_SEGREGATED_QUEUE_CAPACITY, POD_SEGREGATION_KANI_HARNESS_COUNT,
    PodAnteMode, PodSegregationKey, PodVisibilityPolicy, SegregatedPodQueue, SegregatedQueueTicket,
    SegregationQueueError,
};

fn ticket(id: u64, bracket: u8, wait_ticks: u64, key: PodSegregationKey) -> SegregatedQueueTicket {
    SegregatedQueueTicket {
        player_id: id,
        bracket,
        wait_ticks,
        key,
    }
}

#[test]
fn strict_segregation_isolates_ante_visibility_and_override_digest() {
    let std_closed = PodSegregationKey::standard_closed();
    let ante_closed = PodSegregationKey {
        ante_mode: PodAnteMode::AnteEnabled,
        ..std_closed
    };
    let std_open = PodSegregationKey {
        visibility: PodVisibilityPolicy::Open,
        ..std_closed
    };
    let custom_closed = PodSegregationKey {
        override_digest: 0xdead_beef,
        ..std_closed
    };

    let mut q = SegregatedPodQueue::new();
    // 4 standard closed + 3 ante + 2 open + 2 custom -> ONLY the 4 standard closed form a pod.
    for id in 1..=4 {
        q.enqueue(ticket(id, 3, 10, std_closed)).expect("std");
    }
    for id in 10..=12 {
        q.enqueue(ticket(id, 3, 50, ante_closed)).expect("ante");
    }
    for id in 20..=21 {
        q.enqueue(ticket(id, 3, 60, std_open)).expect("open");
    }
    for id in 30..=31 {
        q.enqueue(ticket(id, 3, 70, custom_closed)).expect("custom");
    }

    let pods = q.form_segregated_pods(DEFAULT_MAX_BRACKET_SPREAD);
    assert_eq!(pods.len(), 1);
    assert_eq!(pods[0].key, std_closed);
    assert_eq!(pods[0].player_ids, [1, 2, 3, 4]);
    assert!(pods[0].within_spread_cap);
    assert_eq!(pods[0].bracket_spread, 0);
    assert_eq!(q.len(), 7);
    assert_eq!(POD_SEGREGATION_KANI_HARNESS_COUNT, 2);
}

#[test]
fn queue_capacity_aging_bracket_spread_and_determinism_hold() {
    let key = PodSegregationKey::standard_closed();
    let mut q_cap = SegregatedPodQueue::new();
    for id in 0..u64::try_from(MAX_SEGREGATED_QUEUE_CAPACITY).unwrap_or(256) {
        q_cap.enqueue(ticket(id, 3, 0, key)).expect("within cap");
    }
    assert!(matches!(
        q_cap.enqueue(ticket(999, 3, 0, key)),
        Err(SegregationQueueError::QueueFull { .. })
    ));

    let mut q_a = SegregatedPodQueue::new();
    let mut q_b = SegregatedPodQueue::new();
    // Player 5 waited longest and should be seated ahead of newer arrivals.
    let entries = [
        ticket(1, 3, 1, key),
        ticket(2, 3, 2, key),
        ticket(3, 3, 3, key),
        ticket(4, 3, 4, key),
        ticket(5, 3, 100, key),
    ];
    for t in entries {
        q_a.enqueue(t).expect("a");
    }
    for t in entries.into_iter().rev() {
        q_b.enqueue(t).expect("b");
    }
    q_a.advance_wait_ticks(10);
    q_b.advance_wait_ticks(10);

    let pa = q_a.form_segregated_pods(DEFAULT_MAX_BRACKET_SPREAD);
    let pb = q_b.form_segregated_pods(DEFAULT_MAX_BRACKET_SPREAD);
    assert_eq!(pa, pb);
    assert_eq!(pa[0].player_ids, [2, 3, 4, 5]);
    assert_eq!(pa[0].max_wait_ticks, 110);
    assert_eq!(q_a.len(), 1);
    q_a.advance_wait_ticks(u64::MAX);
    assert_eq!(
        ef_commander_matchmaker::age_wait_ticks_pure(100, u64::MAX),
        u64::MAX
    );
}
