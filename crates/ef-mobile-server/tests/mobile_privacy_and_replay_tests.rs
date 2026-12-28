//! Integration tests for mobile server constant-time tokens, anti-replay, and redaction.

use ef_mobile_server::{
    MOBILE_SECURITY_KANI_HARNESS_COUNT, MobileReplayDecision, MobileReplayWindow,
    MobileSecurityError, MobileSessionSnapshot, MobileSessionVisibility, MobileViewerRole,
    ct_eq_bytes, project_mobile_snapshot, verify_mobile_session_token,
};

#[test]
fn constant_time_token_and_64_slot_replay_window_enforce_boundaries() {
    assert!(ct_eq_bytes(b"token-abc", b"token-abc"));
    assert!(!ct_eq_bytes(b"token-abc", b"token-abd"));
    assert!(!ct_eq_bytes(b"token-abc", b"token-ab"));
    assert_eq!(
        verify_mobile_session_token(b"", b""),
        Err(MobileSecurityError::InvalidSessionToken)
    );
    assert!(verify_mobile_session_token(b"secret-99", b"secret-99").is_ok());

    let mut win = MobileReplayWindow::new();
    assert_eq!(win.check_and_record(0), MobileReplayDecision::RejectedZero);
    assert_eq!(
        win.check_and_record(65),
        MobileReplayDecision::RejectedForwardJump
    );
    assert_eq!(win.check_and_record(10), MobileReplayDecision::Accepted);
    assert_eq!(
        win.check_and_record(10),
        MobileReplayDecision::RejectedDuplicate
    );
    assert_eq!(win.check_and_record(5), MobileReplayDecision::Accepted);
    assert_eq!(
        win.check_and_record(5),
        MobileReplayDecision::RejectedDuplicate
    );
    assert_eq!(
        win.check_and_record(139),
        MobileReplayDecision::RejectedForwardJump
    );
    assert_eq!(win.check_and_record(74), MobileReplayDecision::Accepted);
    assert_eq!(
        win.check_and_record(10),
        MobileReplayDecision::RejectedStale
    );
    assert_eq!(MOBILE_SECURITY_KANI_HARNESS_COUNT, 2);
}

#[test]
fn closed_snapshot_redacts_private_fields_for_opponents_and_spectators() {
    let snap = MobileSessionSnapshot {
        session_id: "mob-pod-42".to_owned(),
        owner_seat: 1,
        visibility: MobileSessionVisibility::Closed,
        private_hand: vec!["Sol Ring".to_owned(), "Plains".to_owned()],
        decklist_cards: vec![
            "Swords to Plowshares".to_owned(),
            "Path to Exile".to_owned(),
        ],
        commanders: vec!["Secret Commander".to_owned()],
    };

    let opp = project_mobile_snapshot(&snap, MobileViewerRole::Seat(2));
    assert!(opp.private_hand.is_empty());
    assert!(opp.decklist_cards.is_empty());
    assert!(opp.commanders.is_empty());
    assert_eq!(opp.hand_count, 2);
    assert_eq!(opp.decklist_count, 2);

    let host = project_mobile_snapshot(&snap, MobileViewerRole::HostValidator);
    assert!(host.private_hand.is_empty());
    assert_eq!(host.decklist_cards.len(), 2);
    assert_eq!(host.commanders.len(), 1);

    let owner = project_mobile_snapshot(&snap, MobileViewerRole::Seat(1));
    assert_eq!(owner.private_hand.len(), 2);
    assert_eq!(owner.decklist_cards.len(), 2);
    assert_eq!(owner.commanders.len(), 1);
    assert_ne!(owner.projection_digest, opp.projection_digest);
}
