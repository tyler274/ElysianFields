//! G144.20 QA suite for `ef-commander-lobby`.
//!
//! Verifies closed-decklist privacy masking for opponents and spectators,
//! host-only authority and launch guards, Commander Bracket `1..=5` bounds, and
//! unanimous 4-seat Ante opt-in preserving unloseable starters and designs.

#![forbid(unsafe_code)]

use ef_commander_lobby::{
    DecklistPrivacyMode, LobbyAuditError, LobbyBoundsError, LobbyLaunchGuardState,
    LobbySeatAnteEntry, SeatBracketEntry, authorize_host_action_pure,
    can_viewer_inspect_decklist_pure, evaluate_lobby_ante_consensus,
    evaluate_lobby_bracket_advisory, evaluate_lobby_privacy_mask_for_viewer,
};
use ef_mtg_deckbuilder::DecklistVisibility;

#[test]
fn lobby_closed_privacy_and_host_launch_guards_fail_closed() {
    for viewer in [None, Some(1), Some(2), Some(3)] {
        let mask = evaluate_lobby_privacy_mask_for_viewer(
            DecklistPrivacyMode::HostValidationOnly,
            0,
            viewer,
            false,
        );
        assert!(!mask.exposes_decklist_cards());
        assert!(!mask.exposes_commanders());
        assert!(!can_viewer_inspect_decklist_pure(
            DecklistVisibility::Closed,
            viewer,
            0,
            false
        ));
    }
    assert!(can_viewer_inspect_decklist_pure(
        DecklistVisibility::Closed,
        Some(1),
        0,
        true
    ));
    assert!(matches!(
        authorize_host_action_pure(1, 0, 4),
        Err(LobbyBoundsError::NotHost {
            actor_seat: 1,
            host_seat: 0
        })
    ));

    let mut guard = LobbyLaunchGuardState::new(4, 0).expect("valid 4-seat guard");
    assert_eq!(guard.visibility, DecklistVisibility::Closed);
    assert!(matches!(
        guard.verify_launch_ready(0),
        Err(LobbyBoundsError::MissingRule0Consensus)
    ));
    guard.rule0_consensus = true;
    for seat in 0..4 {
        guard.set_seat_ready(seat, true).expect("ready");
        guard.mark_deck_validated(0, seat).expect("validate");
    }
    assert!(matches!(
        guard.verify_launch_ready(0),
        Err(LobbyBoundsError::ReadyCheckNotLocked)
    ));
    guard.lock_ready_check(0).expect("lock");
    assert!(guard.verify_launch_ready(0).is_ok());
    assert!(matches!(
        guard.set_visibility(0, DecklistVisibility::Open),
        Err(LobbyBoundsError::ReadyCheckLocked)
    ));
}

#[test]
fn bracket_advisory_and_unanimous_ante_preserve_starters_and_designs() {
    let valid_seats = [
        SeatBracketEntry {
            seat_index: 0,
            bracket: Some(3),
        },
        SeatBracketEntry {
            seat_index: 1,
            bracket: Some(5),
        },
        SeatBracketEntry {
            seat_index: 2,
            bracket: None,
        },
        SeatBracketEntry {
            seat_index: 3,
            bracket: Some(2),
        },
    ];
    let adv = evaluate_lobby_bracket_advisory(3, &valid_seats).expect("advisory");
    assert_eq!(adv.max_spread, 3);
    assert_eq!(adv.unranked_seats, vec![2]);
    assert_eq!(adv.mismatched_seats, vec![1]);

    assert!(matches!(
        evaluate_lobby_bracket_advisory(6, &valid_seats),
        Err(LobbyAuditError::InvalidBracket { bracket: 6, .. })
    ));

    let three_yes = [
        LobbySeatAnteEntry {
            seat_index: 0,
            ante_opt_in: true,
        },
        LobbySeatAnteEntry {
            seat_index: 1,
            ante_opt_in: true,
        },
        LobbySeatAnteEntry {
            seat_index: 2,
            ante_opt_in: true,
        },
        LobbySeatAnteEntry {
            seat_index: 3,
            ante_opt_in: false,
        },
    ];
    let no_ante = evaluate_lobby_ante_consensus(true, &three_yes).expect("consensus");
    assert!(!no_ante.ante_enabled);
    assert!(no_ante.starters_unloseable);
    assert!(no_ante.designs_unloseable);
}
