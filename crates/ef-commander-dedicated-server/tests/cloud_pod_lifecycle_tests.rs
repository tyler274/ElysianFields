//! Integration tests for Cloud Run graceful `SIGTERM` drain, bounded reconnect
//! grace windows, deterministic idle pod eviction, and handoff digest determinism.

use ef_commander_dedicated_server::{
    CloudPodLifecycleConfig, CloudPodLifecycleManager, MAX_POD_SLOTS, PodLifecycleError,
    PodLifecyclePhase,
};

#[test]
fn graceful_sigterm_drain_rejects_admissions_and_transitions_forward() {
    let mut mgr = CloudPodLifecycleManager::new(CloudPodLifecycleConfig {
        max_pod_slots: 2,
        reconnect_grace_ticks: 10,
        idle_evict_ticks: 20,
        drain_deadline_ticks: 15,
    })
    .expect("valid config");

    assert_eq!(mgr.phase(), PodLifecyclePhase::Active);
    assert!(mgr.admit_pod(10, 0b0011, 5).is_ok());
    assert!(mgr.admit_pod(20, 0b0001, 6).is_ok());
    assert_eq!(
        mgr.admit_pod(30, 0b0001, 7),
        Err(PodLifecycleError::PodCapacityExceeded {
            active: 2,
            max_slots: 2,
        })
    );

    assert!(mgr.begin_sigterm_drain(10).is_ok());
    assert_eq!(mgr.phase(), PodLifecyclePhase::Draining);
    assert_eq!(
        mgr.admit_pod(30, 0b0001, 11),
        Err(PodLifecycleError::AdmissionRejectedDraining {
            phase: PodLifecyclePhase::Draining,
        })
    );
    assert_eq!(
        mgr.begin_sigterm_drain(11),
        Err(PodLifecycleError::InvalidPhaseTransition {
            from: PodLifecyclePhase::Draining,
            to: PodLifecyclePhase::Draining,
        })
    );

    // Still connected before deadline -> stays Draining.
    assert_eq!(mgr.advance_drain(20), Ok(PodLifecyclePhase::Draining));
    // Drain deadline reached at tick 10 + 15 = 25 -> HandoffReady.
    assert_eq!(mgr.advance_drain(25), Ok(PodLifecyclePhase::HandoffReady));
    assert!(mgr.mark_terminated(26).is_ok());
    assert_eq!(mgr.phase(), PodLifecyclePhase::Terminated);
    assert_eq!(
        mgr.mark_terminated(27),
        Err(PodLifecycleError::InvalidPhaseTransition {
            from: PodLifecyclePhase::Terminated,
            to: PodLifecyclePhase::Terminated,
        })
    );
}

#[test]
fn reconnect_grace_window_allows_within_bound_and_rejects_expired() {
    let mut mgr = CloudPodLifecycleManager::new(CloudPodLifecycleConfig {
        max_pod_slots: 4,
        reconnect_grace_ticks: 10,
        idle_evict_ticks: 50,
        drain_deadline_ticks: 10,
    })
    .expect("valid config");

    assert!(mgr.admit_pod(1, 0b1111, 100).is_ok());
    assert_eq!(
        mgr.mark_seat_disconnected(1, 4, 100),
        Err(PodLifecycleError::InvalidSeat { seat: 4 })
    );
    assert!(mgr.mark_seat_disconnected(1, 2, 100).is_ok());
    // Seat 0 is still connected.
    assert_eq!(
        mgr.try_reconnect_seat(1, 0, 105),
        Err(PodLifecycleError::SeatNotDisconnected { pod_id: 1, seat: 0 })
    );
    // Inclusive upper bound: tick 110 succeeds (110 - 100 == 10).
    assert!(mgr.try_reconnect_seat(1, 2, 110).is_ok());

    // Disconnect seat 3 at tick 110; tick 121 expires (121 - 110 > 10).
    assert!(mgr.mark_seat_disconnected(1, 3, 110).is_ok());
    assert_eq!(
        mgr.try_reconnect_seat(1, 3, 121),
        Err(PodLifecycleError::ReconnectGraceExpired {
            pod_id: 1,
            seat: 3,
            expired_at_tick: 120,
            now_tick: 121,
        })
    );
    // Non-monotonic tick rejected.
    assert_eq!(
        mgr.try_reconnect_seat(1, 3, 109),
        Err(PodLifecycleError::NonMonotonicTick {
            prev_tick: 121,
            got_tick: 109,
        })
    );
}

#[test]
fn idle_pod_eviction_order_and_handoff_digest_are_deterministic() {
    assert!(matches!(
        CloudPodLifecycleManager::new(CloudPodLifecycleConfig {
            max_pod_slots: MAX_POD_SLOTS + 1,
            ..CloudPodLifecycleConfig::default()
        }),
        Err(PodLifecycleError::InvalidConfig { .. })
    ));

    let cfg = CloudPodLifecycleConfig {
        max_pod_slots: 8,
        reconnect_grace_ticks: 10,
        idle_evict_ticks: 50,
        drain_deadline_ticks: 20,
    };
    let mut m1 = CloudPodLifecycleManager::new(cfg).expect("m1");
    let mut m2 = CloudPodLifecycleManager::new(cfg).expect("m2");

    // Admit in different insertion orders -> identical handoff digest!
    for (id, mask, tick) in [(30, 0b0000, 10), (10, 0b0000, 10), (20, 0b0001, 10)] {
        assert!(m1.admit_pod(id, mask, tick).is_ok());
    }
    for (id, mask, tick) in [(20, 0b0001, 10), (30, 0b0000, 10), (10, 0b0000, 10)] {
        assert!(m2.admit_pod(id, mask, tick).is_ok());
    }
    assert!(m1.touch_pod_activity(10, 15, 3).is_ok());
    assert!(m2.touch_pod_activity(10, 15, 3).is_ok());
    assert_eq!(
        m1.build_handoff_manifest().handoff_digest_hex,
        m2.build_handoff_manifest().handoff_digest_hex
    );

    // At tick 65: pod 30 (idle since 10) and pod 10 (idle since 15) evict in oldest-first order;
    // pod 20 still has seat 0 connected so it is never evicted.
    let evicted = m1.evict_idle_pods(65).expect("evict");
    assert_eq!(evicted, vec![30, 10]);
    assert_eq!(m1.pod_count(), 1);
}
