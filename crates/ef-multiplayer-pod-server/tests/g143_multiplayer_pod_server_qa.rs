#![forbid(unsafe_code)]

use ef_commander_lobby::Rule0Agreement;
use ef_multiplayer_pod_server::{
    AnteVote, ClockConfig, ClockEvent, PodClock, PodConfig, PodIsolationError, PodReplayCursor,
    PodServer, PodServerError, RECONNECT_REPLAY_WINDOW_SIZE, ReconnectRequest,
    ReplayCursorDecision, SeatConnection, evaluate_four_seat_ante_consensus,
    verify_unique_pod_registry,
};
use ef_net_session_sync::SeatZoneState;

fn make_zones(seat: usize) -> SeatZoneState {
    SeatZoneState {
        seat_index: seat,
        display_name: format!("Seat{seat}"),
        life: 40,
        commander_tax: 0,
        hand: vec![format!("PRIVATE_HAND_{seat}")],
        library: vec![format!("PRIVATE_LIB_{seat}")],
        battlefield: Vec::new(),
        graveyard: Vec::new(),
        exile_face_up: Vec::new(),
        exile_face_down: Vec::new(),
        command_zone: vec![format!("CMD_{seat}")],
        stack: Vec::new(),
    }
}

#[test]
fn rule0_consensus_lock_and_duplicate_disconnect_preserve_grace_window() {
    let mut cfg = PodConfig::new("pod-g143", 4).expect("valid config");
    cfg.reconnect_grace_ms = 5_000;
    let mut pod = PodServer::new(cfg).expect("pod");
    let mut tokens = Vec::new();
    for seat in 0..4 {
        tokens.push(
            pod.join_seat(
                seat,
                format!("Seat{seat}"),
                format!("Deck{seat}"),
                format!("CMD_{seat}"),
                make_zones(seat),
            )
            .expect("join"),
        );
    }

    pod.propose_rule0(Rule0Agreement::default())
        .expect("propose");
    for seat in 0..3 {
        assert!(!pod.vote_rule0(seat, true).expect("vote"));
    }
    assert!(matches!(
        pod.lock_rule0(),
        Err(PodServerError::Rule0ConsensusRequired { .. })
    ));
    assert!(pod.vote_rule0(3, true).expect("final vote"));
    let _ = pod.lock_rule0().expect("lock");
    assert!(matches!(
        pod.propose_rule0(Rule0Agreement::default()),
        Err(PodServerError::Rule0Locked { .. })
    ));

    for seat in 0..4 {
        pod.set_ready(seat, true).expect("ready");
    }
    let _ = pod.start_match().expect("start");

    let _ = pod.disconnect_seat(1).expect("first disconnect");
    let first_conn = pod.seat_view(1).expect("view").seats[1].connection;
    let _ = pod.tick_clock(2_000).expect("advance 2s");
    let _ = pod.disconnect_seat(1).expect("duplicate disconnect");
    let second_conn = pod.seat_view(1).expect("view").seats[1].connection;
    assert_eq!(first_conn, second_conn);
    assert!(matches!(second_conn, SeatConnection::Disconnected { .. }));

    let _ = pod.tick_clock(3_001).expect("expire grace");
    let err = pod
        .reconnect_seat(&ReconnectRequest {
            pod_id: "pod-g143".to_owned(),
            seat_index: 1,
            resume_token: tokens[1].clone(),
            last_seen_seq: 0,
        })
        .expect_err("expired seat cannot reconnect");
    assert!(matches!(
        err,
        PodServerError::ReconnectGraceExpired { seat: 1, .. }
    ));
}

#[test]
fn pod_isolation_ante_consensus_and_replay_window_boundaries_hold() {
    assert_eq!(
        verify_unique_pod_registry(&[0, 1]),
        Err(PodIsolationError::InvalidZeroPodId)
    );
    assert_eq!(
        verify_unique_pod_registry(&[7, 7]),
        Err(PodIsolationError::DuplicatePodId { pod_id: 7 })
    );
    assert!(verify_unique_pod_registry(&[1, 2, 3]).is_ok());

    let mut cursor = PodReplayCursor::new();
    assert_eq!(cursor.accept_seq(0), ReplayCursorDecision::RejectZero);
    assert_eq!(
        cursor.accept_seq(RECONNECT_REPLAY_WINDOW_SIZE + 1),
        ReplayCursorDecision::RejectForwardJump {
            highest: 0,
            incoming: RECONNECT_REPLAY_WINDOW_SIZE + 1,
        }
    );
    assert_eq!(cursor.accept_seq(1), ReplayCursorDecision::Accept);
    assert_eq!(
        cursor.accept_seq(1),
        ReplayCursorDecision::RejectDuplicate { incoming: 1 }
    );
    assert_eq!(
        cursor.accept_seq(1 + RECONNECT_REPLAY_WINDOW_SIZE),
        ReplayCursorDecision::Accept
    );
    assert_eq!(
        cursor.accept_seq(1),
        ReplayCursorDecision::RejectStale {
            highest: 1 + RECONNECT_REPLAY_WINDOW_SIZE,
            incoming: 1,
        }
    );

    let all_in = evaluate_four_seat_ante_consensus(42, [AnteVote::OptIn; 4]);
    let one_missing = evaluate_four_seat_ante_consensus(
        42,
        [
            AnteVote::OptIn,
            AnteVote::OptIn,
            AnteVote::OptIn,
            AnteVote::Missing,
        ],
    );
    assert!(all_in.ante_enabled);
    assert!(!one_missing.ante_enabled);
    assert!(one_missing.starter_decks_protected);
    assert!(one_missing.learned_designs_protected);
    assert_ne!(all_in.digest_hex, one_missing.digest_hex);
    assert_eq!(all_in.digest_hex.len(), 16);

    let mut clock = PodClock::new(&[0, 1], ClockConfig::default()).expect("clock");
    clock.pause();
    let reserve_before = clock.seat_state(0).expect("s0").chess_remaining_ms;
    assert_eq!(
        clock.tick(0, 10_000).expect("paused tick"),
        ClockEvent::None
    );
    assert_eq!(
        clock.seat_state(0).expect("s0").chess_remaining_ms,
        reserve_before
    );
    assert_eq!(clock.paused_total_ms(), 10_000);
}
