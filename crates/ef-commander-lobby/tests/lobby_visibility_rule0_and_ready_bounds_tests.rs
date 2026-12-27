use ef_commander_lobby::{
    LobbyBoundsError, LobbyLaunchGuardState, MAX_POD_SEATS, MIN_POD_SEATS,
    authorize_host_action_pure, can_viewer_inspect_decklist_pure,
};
use ef_mtg_deckbuilder::DecklistVisibility;

#[test]
fn host_authority_and_closed_visibility_enforced_fail_closed() {
    assert_eq!(
        LobbyLaunchGuardState::new(MIN_POD_SEATS - 1, 0),
        Err(LobbyBoundsError::InvalidSeatCount { seat_count: 1 })
    );
    assert_eq!(
        LobbyLaunchGuardState::new(MAX_POD_SEATS + 1, 0),
        Err(LobbyBoundsError::InvalidSeatCount { seat_count: 5 })
    );
    assert_eq!(
        authorize_host_action_pure(1, 0, 4),
        Err(LobbyBoundsError::NotHost {
            actor_seat: 1,
            host_seat: 0,
        })
    );

    // Closed hides from opponents and spectators while allowing owner and host validator.
    assert!(can_viewer_inspect_decklist_pure(
        DecklistVisibility::Closed,
        Some(2),
        2,
        false
    ));
    assert!(can_viewer_inspect_decklist_pure(
        DecklistVisibility::Closed,
        Some(0),
        2,
        true
    ));
    assert!(!can_viewer_inspect_decklist_pure(
        DecklistVisibility::Closed,
        Some(1),
        2,
        false
    ));
    assert!(!can_viewer_inspect_decklist_pure(
        DecklistVisibility::Closed,
        None,
        2,
        false
    ));
    // Open permits peers and spectators.
    assert!(can_viewer_inspect_decklist_pure(
        DecklistVisibility::Open,
        Some(1),
        2,
        false
    ));
    assert!(can_viewer_inspect_decklist_pure(
        DecklistVisibility::Open,
        None,
        2,
        false
    ));
}

#[test]
fn ready_check_lock_and_launch_gate_require_all_preconditions() {
    let mut state = LobbyLaunchGuardState::new(4, 0).expect("valid 4-seat pod");
    assert_eq!(
        state.set_visibility(2, DecklistVisibility::Open),
        Err(LobbyBoundsError::NotHost {
            actor_seat: 2,
            host_seat: 0,
        })
    );

    // Host validates all 4 decks while keeping visibility Closed.
    for seat in 0..4 {
        state.mark_deck_validated(0, seat).expect("host validates");
        state.set_seat_ready(seat, true).expect("seat readies");
    }
    state.rule0_consensus = true;

    assert_eq!(
        state.verify_launch_ready(0),
        Err(LobbyBoundsError::ReadyCheckNotLocked)
    );
    state.lock_ready_check(0).expect("host locks ready check");
    assert_eq!(
        state.set_seat_ready(1, false),
        Err(LobbyBoundsError::ReadyCheckLocked)
    );
    assert_eq!(
        state.set_visibility(0, DecklistVisibility::Open),
        Err(LobbyBoundsError::ReadyCheckLocked)
    );
    assert_eq!(state.verify_launch_ready(0), Ok(()));
    assert_eq!(
        state.verify_launch_ready(3),
        Err(LobbyBoundsError::NotHost {
            actor_seat: 3,
            host_seat: 0,
        })
    );
    assert_ne!(state.state_digest(), 0);
}
