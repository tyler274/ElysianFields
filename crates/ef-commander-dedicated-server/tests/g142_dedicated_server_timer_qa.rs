//! G142.39 QA regression tests for `ef-commander-dedicated-server` covering:
//! - Cloud pod lifecycle capacity, reconnect grace window, idle eviction, graceful
//!   `SIGTERM` drain, and deterministic handoff manifest digests.
//! - Room reconnect token recovery vs explicit-leave token rotation and cross-room
//!   pod isolation.
//! - Chess-clock turn timer countdown expiration and post-game-over idempotency.

#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use ef_commander_dedicated_server::{
    CloudPodLifecycleConfig, CloudPodLifecycleManager, CreateRoomRequest, DecklistVisibility,
    MAX_POD_SLOTS, PodLifecycleError, PodLifecyclePhase, RoomId, project_seat_decklist_view,
    room::RoomState,
};
use ef_commander_live_session::{ClientCommand, DeckId};
use ef_format_ruleset_engine::FormatId;

fn make_room_req(name: &str, creator: &str, chess_clock_secs: u64, seed: u64) -> CreateRoomRequest {
    CreateRoomRequest {
        name: name.to_owned(),
        format: FormatId::Commander,
        max_seats: 2,
        password: None,
        allow_spectators: true,
        chess_clock_secs,
        creator_name: creator.to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(seed),
    }
}

#[test]
fn cloud_pod_lifecycle_enforces_capacity_grace_eviction_and_drain_handoff() {
    // Invalid configs fail closed.
    for bad in [
        CloudPodLifecycleConfig {
            max_pod_slots: 0,
            ..CloudPodLifecycleConfig::default()
        },
        CloudPodLifecycleConfig {
            max_pod_slots: MAX_POD_SLOTS + 1,
            ..CloudPodLifecycleConfig::default()
        },
        CloudPodLifecycleConfig {
            reconnect_grace_ticks: 0,
            ..CloudPodLifecycleConfig::default()
        },
        CloudPodLifecycleConfig {
            idle_evict_ticks: 0,
            ..CloudPodLifecycleConfig::default()
        },
    ] {
        assert!(matches!(
            CloudPodLifecycleManager::new(bad),
            Err(PodLifecycleError::InvalidConfig { .. })
        ));
    }

    let cfg = CloudPodLifecycleConfig {
        max_pod_slots: 2,
        reconnect_grace_ticks: 10,
        idle_evict_ticks: 20,
        drain_deadline_ticks: 15,
    };

    let run_lifecycle = || {
        let mut mgr = CloudPodLifecycleManager::new(cfg).expect("valid manager");
        mgr.admit_pod(10, 0b0011, 1).expect("admit pod 10");
        mgr.admit_pod(20, 0b0000, 1).expect("admit empty pod 20");
        assert_eq!(mgr.pod_count(), 2);

        // Duplicate ID and capacity exceeded rejected.
        assert_eq!(
            mgr.admit_pod(10, 0b0001, 2),
            Err(PodLifecycleError::DuplicatePodId { pod_id: 10 })
        );
        assert_eq!(
            mgr.admit_pod(30, 0b0001, 2),
            Err(PodLifecycleError::PodCapacityExceeded {
                active: 2,
                max_slots: 2,
            })
        );

        // Invalid seat and non-monotonic tick rejected.
        assert_eq!(
            mgr.mark_seat_disconnected(10, 4, 3),
            Err(PodLifecycleError::InvalidSeat { seat: 4 })
        );
        assert_eq!(
            mgr.touch_pod_activity(10, 0, 1),
            Err(PodLifecycleError::NonMonotonicTick {
                prev_tick: 2,
                got_tick: 0,
            })
        );

        // Disconnect seat 0 at tick 5; inclusive grace at tick 15 succeeds, seat 1 at tick 16 fails.
        mgr.mark_seat_disconnected(10, 0, 5).expect("disconnect 0");
        mgr.mark_seat_disconnected(10, 1, 5).expect("disconnect 1");
        mgr.try_reconnect_seat(10, 0, 15)
            .expect("inclusive grace boundary succeeds");
        assert!(matches!(
            mgr.try_reconnect_seat(10, 1, 16),
            Err(PodLifecycleError::ReconnectGraceExpired {
                pod_id: 10,
                seat: 1,
                expired_at_tick: 15,
                now_tick: 16,
            })
        ));

        // Idle eviction removes only empty pod 20 (last active at 1, now 22 >= 21).
        let evicted = mgr.evict_idle_pods(22).expect("evict idle");
        assert_eq!(evicted, vec![20]);
        assert_eq!(mgr.pod_count(), 1);

        // Graceful SIGTERM drain blocks new admissions and transitions on deadline.
        mgr.begin_sigterm_drain(25).expect("begin drain");
        assert_eq!(
            mgr.admit_pod(99, 0b0001, 26),
            Err(PodLifecycleError::AdmissionRejectedDraining {
                phase: PodLifecyclePhase::Draining,
            })
        );
        assert_eq!(
            mgr.advance_drain(30).expect("mid drain"),
            PodLifecyclePhase::Draining
        );
        assert_eq!(
            mgr.advance_drain(40).expect("deadline reached"),
            PodLifecyclePhase::HandoffReady
        );
        let manifest = mgr.build_handoff_manifest();
        mgr.mark_terminated(41).expect("terminate");
        manifest
    };

    let m1 = run_lifecycle();
    let m2 = run_lifecycle();
    assert_eq!(m1, m2);
    assert_eq!(m1.handoff_digest_hex, m2.handoff_digest_hex);
    assert_eq!(m1.phase, PodLifecyclePhase::HandoffReady);
    assert_eq!(m1.pods.len(), 1);
}

#[test]
fn room_reconnect_token_recovery_and_explicit_leave_rotation() {
    let (mut room, admin_tok) = RoomState::new(
        RoomId("room-1".to_owned()),
        make_room_req("Timer QA", "Alice", 0, 11),
        10,
        11,
    )
    .expect("create room");
    let (_seat1, bob_tok) = room
        .join_player(20, "Bob".to_owned(), None, DeckId::AstralExpress, None)
        .expect("bob joins");
    room.set_ready(0, true).expect("ready 0");
    room.set_ready(1, true).expect("ready 1");
    room.start_match(0).expect("start match");

    // Post-start transient disconnect preserves token and restores Bob.
    assert!(room.disconnect_seat(1, 20, false));
    assert!(room.reconnect_player(21, 1, "wrong-token").is_err());
    assert!(room.reconnect_player(21, 1, &admin_tok).is_err());
    let _ = room
        .reconnect_player(21, 1, &bob_tok)
        .expect("bob reconnects with preserved token");

    // Post-start explicit leave rotates token so old token fails closed.
    assert!(room.disconnect_seat(1, 21, true));
    assert!(room.reconnect_player(22, 1, &bob_tok).is_err());
}

#[test]
fn room_chess_clock_expiration_and_pod_isolation() {
    let (mut room_a, tok_a0) = RoomState::new(
        RoomId("pod-a".to_owned()),
        make_room_req("Pod A", "Alice", 1, 101),
        1,
        101,
    )
    .expect("create room A");
    let (mut room_b, tok_b0) = RoomState::new(
        RoomId("pod-b".to_owned()),
        make_room_req("Pod B", "Carol", 1, 202),
        2,
        202,
    )
    .expect("create room B");

    // Start both 2-seat matches so disconnects test post-start token isolation and chess clocks.
    let (_s1, _tok_a1) = room_a
        .join_player(5, "Bob".to_owned(), None, DeckId::AstralExpress, None)
        .expect("bob joins room A");
    room_a.set_ready(0, true).expect("ready a0");
    room_a.set_ready(1, true).expect("ready a1");
    room_a.start_match(0).expect("start match A");

    let (_sb1, _tok_b1) = room_b
        .join_player(6, "Dave".to_owned(), None, DeckId::AstralExpress, None)
        .expect("dave joins room B");
    room_b.set_ready(0, true).expect("ready b0");
    room_b.set_ready(1, true).expect("ready b1");
    room_b.start_match(0).expect("start match B");

    // Cross-room tokens cannot authenticate against the other pod.
    assert!(room_a.disconnect_seat(0, 1, false));
    assert!(room_a.reconnect_player(3, 0, &tok_b0).is_err());
    let _ = room_a
        .reconnect_player(3, 0, &tok_a0)
        .expect("room A token restores room A");
    assert!(room_b.disconnect_seat(0, 2, false));
    assert!(room_b.reconnect_player(4, 0, &tok_a0).is_err());

    let t0 = Instant::now();
    // Chess clock does not drain during Mulligan phase.
    let ev_mull = room_a.tick(t0, false, 0);
    assert!(ev_mull.clock_expired_seats.is_empty());

    // Keep hands for both seats to enter ActiveGame, then expire the 1s chess clock.
    room_a
        .submit_command(
            0,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .expect("seat 0 keeps hand");
    room_a
        .submit_command(
            1,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .expect("seat 1 keeps hand");

    let ev0 = room_a.tick(t0 + Duration::from_millis(10), false, 0);
    assert!(ev0.clock_expired_seats.is_empty());

    // Closed visibility hides seat 0's decklist from seat 1 and spectators.
    if let Some(seat0) = room_a.seats[0].as_ref() {
        let peer_view = project_seat_decklist_view(seat0, DecklistVisibility::Closed, Some(1));
        let spec_view = project_seat_decklist_view(seat0, DecklistVisibility::Closed, None);
        assert!(peer_view.decklist_redacted);
        assert!(spec_view.decklist_redacted);
    }

    let ev1 = room_a.tick(t0 + Duration::from_millis(1_500), false, 0);
    assert_eq!(ev1.clock_expired_seats.len(), 1);
    assert!(ev1.state_changed);

    // Subsequent tick after game over does not re-expire any seat.
    let ev2 = room_a.tick(t0 + Duration::from_millis(3_000), false, 0);
    assert!(ev2.clock_expired_seats.is_empty());
}
