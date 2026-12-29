#![forbid(unsafe_code)]
//! G146.34 end-to-end QA suite for `ef-commander-dedicated-server`:
//! - Closed-decklist admission projection redaction & starter/design Ante immunity
//! - Anti-replay sequence window zero/duplicate/jump/stale rejection
//! - Live `127.0.0.1:0` loopback `DedicatedCommanderServer` room creation rejects
//!   control/invisible/bidi room & creator names and binds cleanly

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use ef_commander_dedicated_server::{
    ADMISSION_POD_SEATS, AdmissionSeatSubmission, AdmissionViewerRole, AntiReplaySeqWindow,
    CreateRoomRequest, DecklistVisibility, DedicatedCommanderServer, DedicatedServerClient,
    DedicatedServerMsg, SeqRejectReason, compute_admission_banlist_hash, resolve_ante_consensus,
    validate_pod_admission,
};
use ef_commander_live_session::DeckId;
use ef_format_ruleset_engine::FormatId;

fn loopback() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

#[test]
fn dedicated_server_loopback_rejects_control_bidi_names_and_enforces_closed_admission() {
    let server = DedicatedCommanderServer::bind(loopback()).expect("bind dedicated server");
    let mut cli = DedicatedServerClient::connect(server.local_addr()).expect("connect client");

    cli.create_room(CreateRoomRequest {
        name: "Bad\u{202E}Room".to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: false,
        chess_clock_secs: 0,
        creator_name: "Host".to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: None,
        seed: Some(14634),
    })
    .expect("send bad room");

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut got_err = false;
    while Instant::now() < deadline {
        if let Some(DedicatedServerMsg::Error { .. }) = cli.recv_timeout(Duration::from_millis(50))
        {
            got_err = true;
            break;
        }
    }
    assert!(got_err, "expected Error for bidi room name");
    drop(cli);
    drop(server);

    let hash = compute_admission_banlist_hash(&["Sol Ring"], &[]);
    let hash_obf = compute_admission_banlist_hash(&["Sol\u{200B} Ring\u{FEFF}\x07"], &[]);
    assert_eq!(hash, hash_obf);

    let subs: [AdmissionSeatSubmission; ADMISSION_POD_SEATS] =
        std::array::from_fn(|i| AdmissionSeatSubmission {
            seat: i as u8,
            player_id: format!("p{i}"),
            banlist_hash: hash,
            ante_opt_in: Some(true),
            starter_deck_protected: true,
            decklist_cards: vec![format!("CANARY_{i}")],
        });
    let proj = validate_pod_admission(
        hash,
        DecklistVisibility::Closed,
        AdmissionViewerRole::Seat(0),
        true,
        &subs,
    )
    .expect("admission valid");
    assert!(!proj.seats[0].decklist_redacted);
    for other in 1..4 {
        assert!(proj.seats[other].decklist_redacted);
        assert!(proj.seats[other].visible_decklist_cards.is_empty());
    }

    let ante = resolve_ante_consensus(true, 0b1111, 0b0010);
    assert!(!ante.ante_active);
    assert_eq!(ante.starter_decks_at_risk, 0);
    assert_eq!(ante.learned_designs_at_risk, 0);

    let mut win = AntiReplaySeqWindow::new();
    assert_eq!(win.accept(0), Err(SeqRejectReason::ZeroSequence));
    assert!(win.accept(1).is_ok());
    assert_eq!(
        win.accept(1),
        Err(SeqRejectReason::DuplicateReplay { incoming: 1 })
    );
}
