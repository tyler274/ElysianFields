//! G144.10 endpoint and token-boundary audit suite for `ef-multiplayer-pod-server`.
//!
//! Confirms `ef-multiplayer-pod-server` exposes no URL/HTTP/WS string validators
//! (using in-memory directory IDs and strict lowercase 16-hex reconnect tokens),
//! validates pod capacity bounds, and emits pure-ASCII error diagnostics.

#![forbid(unsafe_code)]

use ef_commander_lobby::Rule0Agreement;
use ef_multiplayer_pod_server::{
    MAX_POD_SEATS, MIN_POD_SEATS, PodConfig, PodDirectoryHost, PodServer, PodServerError,
    ReconnectRequest,
};
use ef_net_session_sync::SeatZoneState;

fn make_zones(seat: usize) -> SeatZoneState {
    SeatZoneState {
        seat_index: seat,
        display_name: format!("Seat{seat}"),
        life: 40,
        commander_tax: 0,
        hand: Vec::new(),
        library: Vec::new(),
        battlefield: Vec::new(),
        graveyard: Vec::new(),
        exile_face_up: Vec::new(),
        exile_face_down: Vec::new(),
        command_zone: vec![format!("CMD_{seat}")],
        stack: Vec::new(),
    }
}

#[test]
fn pod_config_directory_and_reconnect_token_guards_fail_closed() {
    for bad_cap in [0, MIN_POD_SEATS - 1, MAX_POD_SEATS + 1, usize::MAX] {
        let err = PodConfig::new("g144-bad-cap", bad_cap).expect_err("invalid capacity");
        assert!(matches!(err, PodServerError::InvalidSeatCount { .. }));
        assert!(err.to_string().is_ascii());
    }

    let mut host = PodDirectoryHost::new("g144-host");
    let cfg = PodConfig::new("g144-pod-1", MIN_POD_SEATS).expect("valid config");
    let _ = host.create_pod(cfg.clone()).expect("create pod");
    let dup_err = host.create_pod(cfg).expect_err("duplicate pod id");
    assert!(matches!(dup_err, PodServerError::DuplicatePodId { .. }));
    assert!(dup_err.to_string().is_ascii());

    let missing_err = host.pod("missing-pod").expect_err("missing pod");
    assert!(matches!(missing_err, PodServerError::PodNotFound { .. }));
    assert!(missing_err.to_string().is_ascii());

    // Start a 4-seat pod and verify reconnect token strictly rejects URL/control/userinfo strings.
    let mut pod = PodServer::new(PodConfig::new("g144-tok-pod", MIN_POD_SEATS).expect("cfg"))
        .expect("pod server");
    let mut tokens = Vec::new();
    for seat in 0..MIN_POD_SEATS {
        tokens.push(
            pod.join_seat(
                seat,
                format!("Seat{seat}"),
                format!("Deck{seat}"),
                format!("CMD_{seat}"),
                make_zones(seat),
            )
            .expect("seat joins"),
        );
    }
    assert_eq!(tokens[0].len(), 16);
    pod.propose_rule0(Rule0Agreement::default())
        .expect("propose rule0");
    for seat in 0..MIN_POD_SEATS {
        let _ = pod.vote_rule0(seat, true).expect("vote rule0");
    }
    let _ = pod.lock_rule0().expect("lock rule0");
    for seat in 0..MIN_POD_SEATS {
        pod.set_ready(seat, true).expect("ready");
    }
    let _ = pod.start_match().expect("start match");
    let _ = pod.disconnect_seat(0).expect("disconnect seat 0");

    for bad_token in [
        "",
        "http://127.0.0.1",
        "1234@evil.example",
        "0123456789abcde\\",
        "0123456789abcde\n",
        "0123456789ABCDEF",
        "0123456789abcdef0",
        "0123456789abcde",
    ] {
        let err = pod
            .reconnect_seat(&ReconnectRequest {
                pod_id: "g144-tok-pod".to_owned(),
                seat_index: 0,
                resume_token: bad_token.to_owned(),
                last_seen_seq: 0,
            })
            .expect_err("invalid reconnect token");
        assert!(matches!(err, PodServerError::InvalidToken { .. }));
        assert!(err.to_string().is_ascii());
    }

    let _ = pod
        .reconnect_seat(&ReconnectRequest {
            pod_id: "g144-tok-pod".to_owned(),
            seat_index: 0,
            resume_token: tokens[0].clone(),
            last_seen_seq: 0,
        })
        .expect("valid token reconnects");
}
