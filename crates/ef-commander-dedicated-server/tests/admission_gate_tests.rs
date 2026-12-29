//! Integration tests for the authoritative 4-player Commander admission gate.

use ef_commander_dedicated_server::{
    ADMISSION_POD_SEATS, AdmissionGateError, AdmissionSeatSubmission, AdmissionViewerRole,
    AntiReplaySeqWindow, MAX_SEQ_WINDOW, SeqRejectReason, can_expose_admission_decklist,
    compute_admission_banlist_hash, resolve_ante_consensus, validate_pod_admission,
};
use ef_mtg_deckbuilder::DecklistVisibility;

fn make_pod(
    hash: u64,
    opt_ins: [Option<bool>; ADMISSION_POD_SEATS],
) -> [AdmissionSeatSubmission; ADMISSION_POD_SEATS] {
    std::array::from_fn(|i| AdmissionSeatSubmission {
        seat: i as u8,
        player_id: format!("player_{i}"),
        banlist_hash: hash,
        ante_opt_in: opt_ins[i],
        starter_deck_protected: i % 2 == 0,
        decklist_cards: vec![format!("CANARY_CARD_SEAT_{i}")],
    })
}

#[test]
fn rejects_banlist_hash_mismatch_before_match_start() {
    let expected = compute_admission_banlist_hash(&["Mana Crypt", "Dockside"], &[]);
    let same = compute_admission_banlist_hash(&["  dockside ", "MANA CRYPT"], &[]);
    let bad = compute_admission_banlist_hash(&["Sol Ring"], &[]);
    assert_eq!(expected, same);

    let mut pod = make_pod(expected, [Some(true); 4]);
    pod[2].banlist_hash = bad;

    let err = validate_pod_admission(
        expected,
        DecklistVisibility::Closed,
        AdmissionViewerRole::HostValidator,
        true,
        &pod,
    )
    .expect_err("mismatched hash must fail closed");
    assert!(matches!(
        err,
        AdmissionGateError::BanlistHashMismatch { seat: 2, .. }
    ));
}

#[test]
fn redacts_closed_decklists_from_opponents_and_spectators_while_host_and_owner_see() {
    let hash = compute_admission_banlist_hash(&["Mana Crypt"], &[]);
    let pod = make_pod(hash, [Some(true); 4]);

    let host = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::HostValidator,
        true,
        &pod,
    )
    .expect("host valid");
    assert!(host.seats.iter().all(|s| !s.decklist_redacted));

    let seat0 = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::Seat(0),
        true,
        &pod,
    )
    .expect("seat0 valid");
    assert!(!seat0.seats[0].decklist_redacted);
    assert_eq!(
        seat0.seats[0].visible_decklist_cards,
        vec!["CANARY_CARD_SEAT_0"]
    );
    for opp in 1..ADMISSION_POD_SEATS {
        assert!(seat0.seats[opp].decklist_redacted);
        assert!(!seat0.seats[opp].leaks_any_canary(&[
            "CANARY_CARD_SEAT_1",
            "CANARY_CARD_SEAT_2",
            "CANARY_CARD_SEAT_3",
        ]));
    }

    let spec = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::Spectator,
        true,
        &pod,
    )
    .expect("spectator valid");
    assert!(spec.seats.iter().all(|s| s.decklist_redacted));
    assert!(!can_expose_admission_decklist(
        DecklistVisibility::Closed,
        0,
        AdmissionViewerRole::Spectator
    ));
}

#[test]
fn unanimous_ante_consensus_fails_closed_on_decline_or_missing_vote() {
    let hash = compute_admission_banlist_hash(&[], &[]);

    let all_yes = make_pod(hash, [Some(true); 4]);
    let yes_snap = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::HostValidator,
        true,
        &all_yes,
    )
    .expect("all yes");
    assert!(yes_snap.ante_consensus.ante_active);
    assert_eq!(yes_snap.ante_consensus.starter_decks_at_risk, 0);
    assert_eq!(yes_snap.ante_consensus.learned_designs_at_risk, 0);

    let one_no = make_pod(hash, [Some(true), Some(true), Some(false), Some(true)]);
    let no_snap = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::HostValidator,
        true,
        &one_no,
    )
    .expect("one no");
    assert!(!no_snap.ante_consensus.ante_active);
    assert_eq!(no_snap.ante_consensus.starter_decks_at_risk, 0);

    let one_missing = make_pod(hash, [Some(true), None, Some(true), Some(true)]);
    let miss_snap = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::HostValidator,
        true,
        &one_missing,
    )
    .expect("one missing");
    assert!(!miss_snap.ante_consensus.ante_active);

    assert!(!resolve_ante_consensus(false, 0x0F, 0).ante_active);
}

#[test]
fn anti_replay_window_rejects_zero_duplicates_stale_and_out_of_window_jumps() {
    let mut win = AntiReplaySeqWindow::new();
    assert!(matches!(win.accept(0), Err(SeqRejectReason::ZeroSequence)));

    win.accept(10).expect("seq 10");
    win.accept(8).expect("out-of-order seq 8 inside window");
    assert!(matches!(
        win.accept(10),
        Err(SeqRejectReason::DuplicateReplay { incoming: 10 })
    ));
    assert!(matches!(
        win.accept(8),
        Err(SeqRejectReason::DuplicateReplay { incoming: 8 })
    ));
    assert!(matches!(
        win.accept(10 + MAX_SEQ_WINDOW + 1),
        Err(SeqRejectReason::OutOfWindowJump { .. })
    ));

    win.accept(10 + MAX_SEQ_WINDOW).expect("edge jump ok");
    assert_eq!(win.highest_seq(), 10 + MAX_SEQ_WINDOW);
    assert!(matches!(
        win.accept(10),
        Err(SeqRejectReason::StaleTooOld { .. })
    ));
}

#[test]
fn rejects_duplicate_seats_in_pod_admission() {
    let hash = compute_admission_banlist_hash(&[], &[]);
    let mut pod = make_pod(hash, [Some(true); 4]);
    pod[1].seat = 0;

    let err = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::HostValidator,
        true,
        &pod,
    )
    .expect_err("duplicate seats must fail closed");
    assert!(matches!(err, AdmissionGateError::DuplicateSeat { seat: 0 }));
}
