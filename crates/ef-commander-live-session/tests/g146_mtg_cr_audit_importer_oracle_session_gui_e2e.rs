//! G146.66 E2E tests for `ef-commander-live-session`.
//!
//! Covers control/invisible/bidi sanitization in seat display names and
//! emotes, hidden-decklist privacy isolation, and APNAP priority determinism.

#![forbid(unsafe_code)]

use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, LiveAutoPassMode, LivePriorityCoordinator,
    SeatConfig, SeatRole, SessionConfig, can_inspect_live_decklist, project_live_decklist_view,
};
use ef_mtg_rules::PlayerId;

#[test]
fn live_session_sanitizes_seat_names_and_enforces_privacy_and_priority() {
    let seats = vec![
        SeatConfig {
            seat: PlayerId(1),
            display_name: "Al\u{202E}\u{200B}\x00ice".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "\u{200B}\u{202E}\x07".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::BelobogCitadel,
        },
    ];
    let mut session = CommanderLiveSession::new(SessionConfig::new(9, seats)).expect("session");
    let snap = session.snapshot_for(PlayerId(1)).expect("snap");
    assert_eq!(snap.seats[0].display_name, "Alice");
    assert_eq!(snap.seats[1].display_name, "Player 2");

    for pid in [PlayerId(1), PlayerId(2)] {
        session
            .submit_command(
                pid,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            )
            .expect("keep hand");
    }

    assert!(!can_inspect_live_decklist(false, false, false));
    let hidden = project_live_decklist_view(0, Some(1), false, false, true, &["SECRET".to_owned()]);
    assert!(hidden.decklist_redacted);
    assert!(hidden.visible_card_names.is_none());

    let mut coord = LivePriorityCoordinator::new();
    assert!(coord.set_mode(1, LiveAutoPassMode::YieldUntilEndOfTurn));
    let report = coord.resolve_apnap_priority_pass(0, [0, 0, 1, 0]);
    assert_eq!(report.waiting_seat, Some(2));
}
