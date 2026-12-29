#![forbid(unsafe_code)]
//! Regression tests for `ef-multiplayer-pod-server` reconnect authority,
//! grace-window freeze, eliminated-seat rejection, and secret-exposure checks.

use ef_commander_lobby::Rule0Agreement;
use ef_multiplayer_pod_server::{
    ClockConfig, PodConfig, PodServer, PodServerError, ReconnectRequest,
};
use ef_net_session_sync::SeatZoneState;

fn sample_zones(seat: usize, secret_card: &str) -> SeatZoneState {
    SeatZoneState {
        seat_index: seat,
        display_name: format!("P{}", seat + 1),
        life: 40,
        commander_tax: 0,
        hand: vec![secret_card.to_owned()],
        library: vec![format!("LIB-{seat}")],
        battlefield: Vec::new(),
        graveyard: Vec::new(),
        exile_face_up: Vec::new(),
        exile_face_down: Vec::new(),
        command_zone: vec![format!("CMD-{seat}")],
        stack: Vec::new(),
    }
}

fn started_4p_pod() -> (PodServer, Vec<String>) {
    let mut cfg = PodConfig::new("pod-audit", 4).expect("valid 4p pod config");
    cfg.clock_config = ClockConfig {
        chess_reserve_ms: 10_000,
        turn_priority_ms: 5_000,
        warning_threshold_ms: 2_000,
        increment_ms: 0,
        extension_bonus_ms: 1_000,
        initial_extensions: 0,
        max_timeout_strikes: 1,
    };
    cfg.reconnect_grace_ms = 2_000;
    let mut pod = PodServer::new(cfg).expect("pod server");
    let mut tokens = Vec::new();
    for seat in 0..4 {
        let token = pod
            .join_seat(
                seat,
                format!("P{}", seat + 1),
                "Deck",
                format!("CMD-{seat}"),
                sample_zones(seat, &format!("HAND-SECRET-{seat}")),
            )
            .expect("join seat");
        tokens.push(token);
    }
    pod.propose_rule0(Rule0Agreement::default())
        .expect("propose rule0");
    for seat in 0..4 {
        let _ = pod.vote_rule0(seat, true).expect("vote rule0");
    }
    let _ = pod.lock_rule0().expect("lock rule0");
    for seat in 0..4 {
        pod.set_ready(seat, true).expect("ready");
    }
    let _ = pod.start_match().expect("start match");
    (pod, tokens)
}

#[test]
fn duplicate_disconnect_does_not_extend_reconnect_grace_window() {
    let (mut pod, tokens) = started_4p_pod();

    let _ = pod.disconnect_seat(1).expect("first disconnect");
    let _ = pod.tick_clock(1_500).expect("advance within grace");
    // A duplicate disconnect must NOT reset disconnected_at_ms to extend the grace window.
    let _ = pod.disconnect_seat(1).expect("duplicate disconnect");
    let _ = pod.tick_clock(1_000).expect("cross original grace limit");

    let req = ReconnectRequest {
        pod_id: "pod-audit".to_owned(),
        seat_index: 1,
        last_seen_seq: 0,
        resume_token: tokens[1].clone(),
    };
    let err = pod
        .reconnect_seat(&req)
        .expect_err("grace window must have expired based on first disconnect");
    assert!(matches!(
        err,
        PodServerError::ReconnectGraceExpired { seat: 1, .. }
    ));
}

#[test]
fn eliminated_seat_cannot_reconnect_and_resurrect() {
    let (mut pod, tokens) = started_4p_pod();
    // Seat 0 has 1 timeout strike limit and 0 extensions; 5_000 ms eliminates seat 0.
    let _ = pod.tick_clock(5_000).expect("eliminate seat 0 on timeout");

    let req = ReconnectRequest {
        pod_id: "pod-audit".to_owned(),
        seat_index: 0,
        last_seen_seq: 0,
        resume_token: tokens[0].clone(),
    };
    let err = pod
        .reconnect_seat(&req)
        .expect_err("eliminated seat must not reconnect");
    assert_eq!(err, PodServerError::SeatEliminated { seat: 0 });
    assert_eq!(pod.reconnects_succeeded(), 0);
    assert_eq!(pod.reconnects_rejected(), 1);
}

#[test]
fn pod_view_redacts_secrets_and_ignores_empty_secret_needle() {
    let (mut pod, tokens) = started_4p_pod();
    let seat0_view = pod.seat_view(0).expect("seat 0 view");
    assert!(!seat0_view.exposes_secret(""));
    assert!(!seat0_view.exposes_secret(&tokens[0]));
    assert!(!seat0_view.exposes_secret(&tokens[1]));
    assert!(seat0_view.exposes_card_name("HAND-SECRET-0"));
    assert!(!seat0_view.exposes_card_name("HAND-SECRET-1"));
}
