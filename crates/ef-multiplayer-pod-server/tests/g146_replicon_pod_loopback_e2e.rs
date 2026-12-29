#![forbid(unsafe_code)]

//! Live 4-seat `PodServer` + `PodDirectoryHost` loopback lifecycle E2E tests
//! verifying `DecklistPrivacyMode::HostValidationOnly` (`Closed`) redaction,
//! full hidden-zone fog-of-war across all 4 seat views and spectator view,
//! priority/turn progression, wrong-seat/forged reconnect rejection, and valid
//! catch-up recovery.

use ef_commander_lobby::{DecklistPrivacyMode, Rule0Agreement};
use ef_multiplayer_pod_server::{
    PodAction, PodConfig, PodDirectoryHost, PodIsolationError, PodReplayCursor, PodScopedEnvelope,
    PodSeatBinding, PodSeatDeckSnapshot, PodServer, PodServerError, ReconnectRequest,
    ReplayCursorDecision, redact_pod_seat_snapshot, validate_pod_command_scope,
};
use ef_net_session_sync::SeatZoneState;

fn make_zones(seat: usize) -> SeatZoneState {
    SeatZoneState {
        seat_index: seat,
        display_name: format!("Pilot{seat}"),
        life: 40,
        commander_tax: 0,
        hand: vec![format!("CLOSED_HAND_S{seat}")],
        library: vec![format!("CLOSED_LIB_S{seat}")],
        battlefield: vec![format!("PUBLIC_BF_S{seat}")],
        graveyard: vec![format!("PUBLIC_GY_S{seat}")],
        exile_face_up: vec![format!("PUBLIC_EXILE_S{seat}")],
        exile_face_down: vec![format!("CLOSED_EXILE_DOWN_S{seat}")],
        command_zone: vec![format!("PUBLIC_CMD_S{seat}")],
        stack: Vec::new(),
    }
}

fn assert_full_fog_of_war(pod: &mut PodServer, tokens: &[String]) {
    for viewer in 0..4 {
        let view = pod.seat_view(viewer).expect("seat view");
        assert!(view.exposes_card_name(&format!("CLOSED_HAND_S{viewer}")));
        assert!(view.exposes_card_name(&format!("PUBLIC_BF_S{viewer}")));
        for (other, tok) in tokens.iter().enumerate().take(4) {
            assert!(!view.exposes_secret(tok));
            assert!(!view.exposes_card_name(&format!("CLOSED_LIB_S{other}")));
            if other != viewer {
                assert!(!view.exposes_card_name(&format!("CLOSED_HAND_S{other}")));
                assert!(!view.exposes_card_name(&format!("CLOSED_EXILE_DOWN_S{other}")));
            }
        }
    }

    let spec = pod.spectator_view("spec-main").expect("spectator view");
    for (seat, tok) in tokens.iter().enumerate().take(4) {
        assert!(!spec.exposes_secret(tok));
        assert!(!spec.exposes_card_name(&format!("CLOSED_HAND_S{seat}")));
        assert!(!spec.exposes_card_name(&format!("CLOSED_LIB_S{seat}")));
        assert!(!spec.exposes_card_name(&format!("CLOSED_EXILE_DOWN_S{seat}")));
        assert!(spec.exposes_card_name(&format!("PUBLIC_BF_S{seat}")));
        assert!(spec.exposes_card_name(&format!("PUBLIC_CMD_S{seat}")));
    }
}

#[test]
fn four_seat_pod_lifecycle_enforces_closed_privacy_priority_and_reconnect() {
    let mut host = PodDirectoryHost::new("host-g146");
    let cfg = PodConfig::new("pod-g146-e2e", 4).expect("valid pod config");
    host.create_pod(cfg).expect("create pod in directory");

    let pod = host.pod_mut("pod-g146-e2e").expect("pod lookup");
    let mut tokens = Vec::with_capacity(4);
    for seat in 0..4 {
        let tok = pod
            .join_seat(
                seat,
                format!("Pilot{seat}"),
                format!("ClosedDeck{seat}"),
                format!("PUBLIC_CMD_S{seat}"),
                make_zones(seat),
            )
            .expect("join seat");
        tokens.push(tok);
    }

    let rule0 = Rule0Agreement::default();
    pod.propose_rule0(rule0).expect("propose rule0");
    for seat in 0..4 {
        let _ = pod.vote_rule0(seat, true).expect("vote yes");
    }
    let _ = pod.lock_rule0().expect("lock rule0");
    for seat in 0..4 {
        pod.set_ready(seat, true).expect("ready seat");
    }
    let _ = pod.start_match().expect("start match");
    pod.register_spectator("spec-main")
        .expect("register spectator");

    // Verify full hidden-zone isolation across all 4 seats + spectator.
    assert_full_fog_of_war(pod, &tokens);

    // Verify HostValidationOnly decklist projection redacts every opponent and spectator.
    let deck_snap = PodSeatDeckSnapshot {
        pod_id: 146,
        seat_id: 1,
        commanders: vec![101],
        decklist_cards: vec![101, 102, 103],
        hand_cards: vec![201],
        library_top: Some(301),
        deck_count: 99,
        hand_count: 1,
    };
    let owner_proj = redact_pod_seat_snapshot(
        &deck_snap,
        146,
        Some(1),
        false,
        DecklistPrivacyMode::HostValidationOnly,
    )
    .expect("owner projection");
    assert_eq!(owner_proj.decklist_cards, vec![101, 102, 103]);
    assert_eq!(owner_proj.hand_cards, vec![201]);
    assert_eq!(owner_proj.library_top, Some(301));

    for viewer in [Some(0), Some(2), Some(3), None] {
        let redacted = redact_pod_seat_snapshot(
            &deck_snap,
            146,
            viewer,
            false,
            DecklistPrivacyMode::HostValidationOnly,
        )
        .expect("redacted projection");
        assert!(redacted.redacted);
        assert!(redacted.commanders.is_empty());
        assert!(redacted.decklist_cards.is_empty());
        assert!(redacted.hand_cards.is_empty());
        assert_eq!(redacted.library_top, None);
    }

    // Drive full 4-seat priority pass / end-turn cycle; verify out-of-turn fails closed.
    assert!(matches!(
        pod.submit_action(1, PodAction::PassPriority),
        Err(PodServerError::NotActiveSeat {
            expected: 0,
            got: 1
        })
    ));
    for seat in 0..4 {
        let _ = pod
            .submit_action(seat, PodAction::PassPriority)
            .expect("active seat pass priority");
    }
    // After 4 passes priority returns to seat 0, which can now end its turn.
    let _ = pod
        .submit_action(0, PodAction::EndTurn)
        .expect("active seat 0 end turn");
    assert_full_fog_of_war(pod, &tokens);

    // Disconnect seat 2 and verify wrong-seat + forged resume tokens fail closed.
    let drop_seq = pod.disconnect_seat(2).expect("disconnect seat 2");
    let wrong_err = pod
        .reconnect_seat(&ReconnectRequest {
            pod_id: "pod-g146-e2e".to_owned(),
            seat_index: 2,
            last_seen_seq: drop_seq,
            resume_token: tokens[1].clone(),
        })
        .expect_err("wrong-seat token must fail");
    assert!(matches!(
        wrong_err,
        PodServerError::InvalidToken { seat: 2, .. }
    ));

    let mut forged = tokens[2].clone();
    let tail = forged.pop().expect("non-empty token");
    forged.push(if tail == 'a' { 'b' } else { 'a' });
    let forged_err = pod
        .reconnect_seat(&ReconnectRequest {
            pod_id: "pod-g146-e2e".to_owned(),
            seat_index: 2,
            last_seen_seq: drop_seq,
            resume_token: forged,
        })
        .expect_err("forged token must fail");
    assert!(matches!(
        forged_err,
        PodServerError::InvalidToken { seat: 2, .. }
    ));

    // Valid reconnect restores seat 2 with exact checksum parity and zero foreign leaks.
    let catchup = pod
        .reconnect_seat(&ReconnectRequest {
            pod_id: "pod-g146-e2e".to_owned(),
            seat_index: 2,
            last_seen_seq: drop_seq,
            resume_token: tokens[2].clone(),
        })
        .expect("valid reconnect");
    assert_eq!(catchup.sync_checksum, pod.sync_checksum());
    let serialized = serde_json::to_string(&catchup).expect("serialize catchup");
    assert!(serialized.contains("CLOSED_HAND_S2"));
    for other in [0_usize, 1, 3] {
        assert!(!serialized.contains(&format!("CLOSED_HAND_S{other}")));
        assert!(!serialized.contains(&format!("CLOSED_LIB_S{other}")));
        assert!(!serialized.contains(&format!("CLOSED_EXILE_DOWN_S{other}")));
        assert!(!serialized.contains(&tokens[other]));
    }
    assert_full_fog_of_war(pod, &tokens);

    // Cross-pod command scope + anti-replay cursor guards hold.
    let bindings = [PodSeatBinding {
        pod_id: 146,
        seat_id: 2,
        expected_token: [0x5A; 32],
    }];
    assert_eq!(
        validate_pod_command_scope(
            146,
            &bindings,
            &PodScopedEnvelope {
                pod_id: 999,
                seat_id: 2,
                session_token: [0x5A; 32],
                sequence: 1,
            }
        ),
        Err(PodIsolationError::CrossPodRejected {
            expected_pod_id: 146,
            got_pod_id: 999,
        })
    );
    let mut cursor = PodReplayCursor::new();
    assert_eq!(cursor.accept_seq(1), ReplayCursorDecision::Accept);
    assert!(matches!(
        cursor.accept_seq(1),
        ReplayCursorDecision::RejectDuplicate { incoming: 1 }
    ));
}
