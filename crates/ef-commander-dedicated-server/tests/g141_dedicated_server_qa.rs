//! G141.42 QA integration tests for `ef-commander-dedicated-server`.
//!
//! Covers Rule-0 banlist hash determinism, `Open`/`Closed` decklist visibility
//! and per-seat projection isolation, unanimous Ante opt-in and starter-deck
//! protection, 64-slot anti-replay sequence window bounds, `EFNT` frame size
//! and checksum bounds, and deterministic admission snapshot digests.

#![forbid(unsafe_code)]

use ef_commander_dedicated_server::{
    AdmissionGateError, AdmissionSeatSubmission, AdmissionViewerRole, AntiReplaySeqWindow,
    AutoYieldMode, DEFAULT_MAX_PAYLOAD_BYTES, DecklistVisibility, DedicatedClientMsg,
    MAX_SEQ_WINDOW, SeqRejectReason, can_expose_admission_decklist, check_unique_four_seats,
    compute_admission_banlist_hash, decode_client_frame, encode_client_frame,
    project_seat_decklist_view, resolve_ante_consensus, room::RoomSeat, validate_pod_admission,
};
use ef_commander_live_session::DeckId;
use ef_mtg_deckbuilder::{DeckEntry, DeckList};

fn sample_submissions(
    banlist_hash: u64,
    ante_opt_in: Option<bool>,
) -> [AdmissionSeatSubmission; 4] {
    std::array::from_fn(|idx| AdmissionSeatSubmission {
        seat: u8::try_from(idx).expect("seat fits u8"),
        player_id: format!("player_{idx}"),
        banlist_hash,
        ante_opt_in,
        starter_deck_protected: true,
        decklist_cards: vec![format!("SECRET_CANARY_SEAT_{idx}"), "Sol Ring".to_owned()],
    })
}

fn sample_room_seat(seat: u8, name: &str) -> RoomSeat {
    RoomSeat {
        seat,
        token: format!("tok-{seat}"),
        player_name: name.to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: Some(DeckList {
            name: Some(format!("SecretDeck-{seat}")),
            commander: vec![DeckEntry::new(1, "Himeko, Trailblazer")],
            companion: Vec::new(),
            deck: vec![DeckEntry::new(99, "Mountain")],
            sideboard: Vec::new(),
            maybeboard: Vec::new(),
        }),
        deck_validated: true,
        deck_card_count: 100,
        is_bot: false,
        connected: true,
        ready: true,
        conn_id: Some(u64::from(seat) + 1),
        remaining_clock_ms: 300_000,
        auto_yield: AutoYieldMode::None,
        auto_pass_no_moves: true,
        last_seen_log_seq: 0,
    }
}

#[test]
fn banlist_hash_is_order_case_insensitive_and_deterministic() {
    let h1 = compute_admission_banlist_hash(
        &["Mana Crypt", "  Jeweled Lotus  ", "mana crypt"],
        &["Coalition Victory"],
    );
    let h2 =
        compute_admission_banlist_hash(&["jeweled lotus", "MANA CRYPT"], &["  coalition victory "]);
    let h3 = compute_admission_banlist_hash(&["Mana Crypt"], &[]);
    assert_eq!(h1, h2);
    assert_ne!(h1, h3);
}

#[test]
fn closed_visibility_isolates_decklists_per_seat_and_open_exposes_all() {
    // Low-level predicate checks.
    assert!(can_expose_admission_decklist(
        DecklistVisibility::Closed,
        1,
        AdmissionViewerRole::Seat(1)
    ));
    assert!(can_expose_admission_decklist(
        DecklistVisibility::Closed,
        1,
        AdmissionViewerRole::HostValidator
    ));
    assert!(!can_expose_admission_decklist(
        DecklistVisibility::Closed,
        1,
        AdmissionViewerRole::Seat(2)
    ));
    assert!(!can_expose_admission_decklist(
        DecklistVisibility::Closed,
        1,
        AdmissionViewerRole::Spectator
    ));
    assert!(can_expose_admission_decklist(
        DecklistVisibility::Open,
        1,
        AdmissionViewerRole::Spectator
    ));

    // Room-seat projection redacts both deck name and contents for non-owners under Closed.
    let seat0 = sample_room_seat(0, "Alice");
    let owner_view = project_seat_decklist_view(&seat0, DecklistVisibility::Closed, Some(0));
    assert!(!owner_view.decklist_redacted);
    assert_eq!(owner_view.custom_deck_name.as_deref(), Some("SecretDeck-0"));
    assert!(owner_view.visible_decklist.is_some());

    let peer_closed = project_seat_decklist_view(&seat0, DecklistVisibility::Closed, Some(1));
    assert!(peer_closed.decklist_redacted);
    assert!(peer_closed.custom_deck_name.is_none());
    assert!(peer_closed.visible_decklist.is_none());

    let spec_closed = project_seat_decklist_view(&seat0, DecklistVisibility::Closed, None);
    assert!(spec_closed.decklist_redacted);
    assert!(spec_closed.custom_deck_name.is_none());
    assert!(spec_closed.visible_decklist.is_none());

    let spec_open = project_seat_decklist_view(&seat0, DecklistVisibility::Open, None);
    assert!(!spec_open.decklist_redacted);
    assert_eq!(spec_open.custom_deck_name.as_deref(), Some("SecretDeck-0"));
    assert!(spec_open.visible_decklist.is_some());
}

#[test]
fn pod_admission_enforces_unique_seats_banlist_parity_ante_and_determinism() {
    assert_eq!(check_unique_four_seats([0, 1, 2, 3]), Ok(()));
    assert_eq!(check_unique_four_seats([0, 1, 1, 3]), Err(1));
    assert_eq!(check_unique_four_seats([0, 1, 2, 4]), Err(4));

    let hash = compute_admission_banlist_hash(&["Flash"], &[]);
    let subs = sample_submissions(hash, Some(true));

    // Spectator under Closed sees zero secret canary cards from any seat.
    let spec_a = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::Spectator,
        true,
        &subs,
    )
    .expect("valid admission");
    let spec_b = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::Spectator,
        true,
        &subs,
    )
    .expect("repeat admission");
    assert_eq!(spec_a.digest_fnv1a64, spec_b.digest_fnv1a64);
    assert_eq!(spec_a, spec_b);
    assert!(spec_a.ante_consensus.ante_active);
    assert_eq!(spec_a.ante_consensus.starter_decks_at_risk, 0);
    assert_eq!(spec_a.ante_consensus.learned_designs_at_risk, 0);
    for projected in &spec_a.seats {
        assert!(projected.decklist_redacted);
        assert!(projected.visible_decklist_cards.is_empty());
        assert!(!projected.leaks_any_canary(&[
            "SECRET_CANARY_SEAT_0",
            "SECRET_CANARY_SEAT_1",
            "SECRET_CANARY_SEAT_2",
            "SECRET_CANARY_SEAT_3",
        ]));
    }

    // Seat 2 under Closed sees only its own canary.
    let seat2_snap = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::Seat(2),
        false,
        &subs,
    )
    .expect("seat2 admission");
    assert!(!seat2_snap.seats[2].decklist_redacted);
    assert!(seat2_snap.seats[2].leaks_any_canary(&["SECRET_CANARY_SEAT_2"]));
    for other in [0usize, 1, 3] {
        assert!(seat2_snap.seats[other].decklist_redacted);
        assert!(seat2_snap.seats[other].visible_decklist_cards.is_empty());
    }

    // Non-unanimous Ante fails closed.
    let partial = resolve_ante_consensus(true, 0b0111, 0b1000);
    assert!(!partial.ante_active);
    assert_eq!(partial.starter_decks_at_risk, 0);

    // Mismatched banlist hash rejects admission fail-closed.
    let mut bad_banlist = subs.clone();
    bad_banlist[3].banlist_hash = hash ^ 1;
    assert_eq!(
        validate_pod_admission(
            hash,
            DecklistVisibility::Closed,
            AdmissionViewerRole::HostValidator,
            false,
            &bad_banlist,
        ),
        Err(AdmissionGateError::BanlistHashMismatch {
            seat: 3,
            expected: hash,
            actual: hash ^ 1,
        })
    );
}

#[test]
fn anti_replay_window_and_frame_size_checksum_bounds_fail_closed() {
    let mut win = AntiReplaySeqWindow::new();
    assert_eq!(win.accept(0), Err(SeqRejectReason::ZeroSequence));
    win.accept(1).expect("seq 1");
    assert_eq!(
        win.accept(1),
        Err(SeqRejectReason::DuplicateReplay { incoming: 1 })
    );
    assert_eq!(
        win.accept(1 + MAX_SEQ_WINDOW + 1),
        Err(SeqRejectReason::OutOfWindowJump {
            highest: 1,
            incoming: 1 + MAX_SEQ_WINDOW + 1,
        })
    );
    win.accept(1 + MAX_SEQ_WINDOW).expect("edge jump accepted");
    assert_eq!(
        win.accept(1),
        Err(SeqRejectReason::StaleTooOld {
            highest: 1 + MAX_SEQ_WINDOW,
            incoming: 1,
        })
    );

    // Valid EFNT client frame round-trips and rejects oversized cap or bit-flip tampering.
    let msg = DedicatedClientMsg::ListRooms;
    let encoded =
        encode_client_frame(0, 1, 0, &msg, DEFAULT_MAX_PAYLOAD_BYTES).expect("encode frame");
    let decoded = decode_client_frame(&encoded, DEFAULT_MAX_PAYLOAD_BYTES).expect("decode frame");
    assert_eq!(decoded.message, msg);

    assert!(decode_client_frame(&encoded, 4).is_err());

    let mut corrupted = encoded;
    let last = corrupted.len() - 1;
    corrupted[last] ^= 0xFF;
    assert!(decode_client_frame(&corrupted, DEFAULT_MAX_PAYLOAD_BYTES).is_err());
}
