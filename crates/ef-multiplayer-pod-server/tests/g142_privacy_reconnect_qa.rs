//! G142.15 security and QA regression tests for `ef-multiplayer-pod-server`.
//!
//! Covers 4-seat hidden-zone isolation (hands, libraries, face-down exile,
//! resume tokens), out-of-turn / forged-seat / wrong-token rejection, reconnect
//! catch-up checksum recovery, and cross-pod `DecklistPrivacyMode` redaction.

#![forbid(unsafe_code)]

use ef_commander_lobby::{DecklistPrivacyMode, Rule0Agreement};
use ef_multiplayer_pod_server::{
    PodAction, PodConfig, PodIsolationError, PodSeatDeckSnapshot, PodServer, PodServerError,
    ReconnectRequest, ct_eq_bytes, redact_pod_seat_snapshot,
};
use ef_net_session_sync::SeatZoneState;

fn make_tagged_zones(seat: usize) -> SeatZoneState {
    SeatZoneState {
        seat_index: seat,
        display_name: format!("Player{seat}"),
        life: 40,
        commander_tax: 0,
        hand: vec![format!("HAND_S{seat}_SECRET")],
        library: vec![format!("LIB_S{seat}_SECRET")],
        battlefield: vec![format!("BF_S{seat}_PUB")],
        graveyard: vec![format!("GY_S{seat}_PUB")],
        exile_face_up: vec![format!("EXILE_UP_S{seat}_PUB")],
        exile_face_down: vec![format!("EXILE_DOWN_S{seat}_SECRET")],
        command_zone: vec![format!("CMD_S{seat}_PUB")],
        stack: Vec::new(),
    }
}

fn started_pod_4p() -> (PodServer, Vec<String>) {
    let cfg = PodConfig::new("pod-g142-priv", 4).expect("valid 4p config");
    let mut pod = PodServer::new(cfg).expect("pod server");
    let mut tokens = Vec::new();
    for seat in 0..4 {
        let tok = pod
            .join_seat(
                seat,
                format!("Player{seat}"),
                format!("Deck{seat}"),
                format!("CMD_S{seat}_PUB"),
                make_tagged_zones(seat),
            )
            .expect("join seat");
        tokens.push(tok);
    }
    pod.propose_rule0(Rule0Agreement::default())
        .expect("propose rule0");
    for seat in 0..4 {
        let _ = pod.vote_rule0(seat, true).expect("vote yes");
    }
    let _ = pod.lock_rule0().expect("lock rule0");
    for seat in 0..4 {
        pod.set_ready(seat, true).expect("ready");
    }
    let _ = pod.start_match().expect("start match");
    (pod, tokens)
}

#[test]
fn pod_views_isolate_hands_libraries_facedown_exile_and_tokens() {
    let (mut pod, tokens) = started_pod_4p();

    // Unregistered spectator fails closed.
    assert!(matches!(
        pod.spectator_view("ghost-spectator"),
        Err(PodServerError::SpectatorNotFound { .. })
    ));

    // Every seated player sees only own hand and never opponent hidden zones or any token.
    for viewer in 0..4 {
        let view = pod.seat_view(viewer).expect("seat view");
        assert!(view.exposes_card_name(&format!("HAND_S{viewer}_SECRET")));
        assert!(view.exposes_card_name(&format!("BF_S{viewer}_PUB")));
        for (other, other_tok) in tokens.iter().enumerate().take(4) {
            assert!(!view.exposes_secret(other_tok));
            assert!(!view.exposes_card_name(&format!("LIB_S{other}_SECRET")));
            if other != viewer {
                assert!(!view.exposes_card_name(&format!("HAND_S{other}_SECRET")));
                assert!(!view.exposes_card_name(&format!("EXILE_DOWN_S{other}_SECRET")));
            }
        }
    }

    // Registered spectator sees zero hidden zones and zero resume tokens.
    pod.register_spectator("spec-1")
        .expect("register spectator");
    let spec_view = pod.spectator_view("spec-1").expect("spectator view");
    for (seat, tok) in tokens.iter().enumerate().take(4) {
        assert!(!spec_view.exposes_secret(tok));
        assert!(!spec_view.exposes_card_name(&format!("HAND_S{seat}_SECRET")));
        assert!(!spec_view.exposes_card_name(&format!("LIB_S{seat}_SECRET")));
        assert!(!spec_view.exposes_card_name(&format!("EXILE_DOWN_S{seat}_SECRET")));
        assert!(spec_view.exposes_card_name(&format!("BF_S{seat}_PUB")));
    }
}

#[test]
fn out_of_turn_forged_seat_and_bad_token_rejections_and_reconnect_recovery() {
    let (mut pod, tokens) = started_pod_4p();
    let digest_before = pod.audit_digest();
    let checksum_before = pod.sync_checksum();

    // Non-active seat cannot pass priority, end turn, or inject state delta.
    for action in [
        PodAction::PassPriority,
        PodAction::EndTurn,
        PodAction::Delta {
            tick_advance: 1,
            ops: Vec::new(),
        },
    ] {
        let err = pod
            .submit_action(1, action)
            .expect_err("out-of-turn action must fail closed");
        assert!(matches!(
            err,
            PodServerError::NotActiveSeat {
                expected: 0,
                got: 1
            }
        ));
    }
    assert_eq!(pod.audit_digest(), digest_before);
    assert_eq!(pod.sync_checksum(), checksum_before);

    // Forged out-of-range seat fails closed.
    assert!(pod.submit_action(9, PodAction::PassPriority).is_err());
    assert_eq!(pod.audit_digest(), digest_before);

    // Disconnect seat 2; wrong resume token fails closed without leaking secrets.
    let dseq = pod.disconnect_seat(2).expect("disconnect seat 2");
    let mut forged = tokens[2].clone();
    let last = forged.pop().expect("non-empty token");
    forged.push(if last == '0' { '1' } else { '0' });
    let err = pod
        .reconnect_seat(&ReconnectRequest {
            pod_id: "pod-g142-priv".to_owned(),
            seat_index: 2,
            last_seen_seq: dseq,
            resume_token: forged,
        })
        .expect_err("forged token must fail");
    assert!(matches!(err, PodServerError::InvalidToken { seat: 2, .. }));

    // Valid reconnect returns catch-up with matching checksum and zero opponent leaks.
    let catchup = pod
        .reconnect_seat(&ReconnectRequest {
            pod_id: "pod-g142-priv".to_owned(),
            seat_index: 2,
            last_seen_seq: dseq,
            resume_token: tokens[2].clone(),
        })
        .expect("valid reconnect");
    assert_eq!(catchup.sync_checksum, pod.sync_checksum());
    let catchup_json = serde_json::to_string(&catchup).expect("serialize catchup");
    for other in [0_usize, 1, 3] {
        assert!(!catchup_json.contains(&format!("HAND_S{other}_SECRET")));
        assert!(!catchup_json.contains(&format!("LIB_S{other}_SECRET")));
        assert!(!catchup_json.contains(&format!("EXILE_DOWN_S{other}_SECRET")));
        assert!(!catchup_json.contains(&tokens[other]));
    }
}

#[test]
fn cross_pod_privacy_blocks_foreign_viewers_and_enforces_owner_visibility() {
    let snap = PodSeatDeckSnapshot {
        pod_id: 42,
        seat_id: 1,
        commanders: vec![901],
        decklist_cards: vec![901, 902, 903],
        hand_cards: vec![501],
        library_top: Some(601),
        deck_count: 99,
        hand_count: 1,
    };

    // Foreign pod rejected even for host validator under FullOpenDecklists.
    assert_eq!(
        redact_pod_seat_snapshot(
            &snap,
            99,
            Some(1),
            true,
            DecklistPrivacyMode::FullOpenDecklists
        ),
        Err(PodIsolationError::CrossPodRejected {
            expected_pod_id: 42,
            got_pod_id: 99,
        })
    );

    // Owner sees own hand/library/decklist even under HostValidationOnly.
    let owner_view = redact_pod_seat_snapshot(
        &snap,
        42,
        Some(1),
        false,
        DecklistPrivacyMode::HostValidationOnly,
    )
    .expect("owner view");
    assert_eq!(owner_view.commanders, vec![901]);
    assert_eq!(owner_view.decklist_cards, vec![901, 902, 903]);
    assert_eq!(owner_view.hand_cards, vec![501]);
    assert_eq!(owner_view.library_top, Some(601));

    // Opponent under HostValidationOnly sees zero cards and zero hidden zones.
    let opp_view = redact_pod_seat_snapshot(
        &snap,
        42,
        Some(0),
        false,
        DecklistPrivacyMode::HostValidationOnly,
    )
    .expect("opponent view");
    assert!(opp_view.commanders.is_empty());
    assert!(opp_view.decklist_cards.is_empty());
    assert!(opp_view.hand_cards.is_empty());
    assert_eq!(opp_view.library_top, None);
    assert!(opp_view.redacted);

    // Constant-time equality checks unequal lengths and trailing byte differences.
    assert!(ct_eq_bytes(b"abc", b"abc"));
    assert!(!ct_eq_bytes(b"abc", b"abd"));
    assert!(!ct_eq_bytes(b"abc", b"ab"));
}
