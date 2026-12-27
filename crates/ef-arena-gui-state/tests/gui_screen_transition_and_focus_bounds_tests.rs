//! Integration tests for bounded navigation history depth, modal overlay
//! mutual-exclusion invariants, and deterministic keyboard focus-ring wraparound.

use ef_arena_gui_state::{
    ArenaScreen, BoundedNavHistory, GuiBoundsError, GuiModalKind, GuiModalMutexState,
    MAX_NAV_HISTORY_CAP, bounded_push_len_pure, focus_ring_step_checked, focus_ring_step_pure,
    is_modal_mask_exclusive_pure, transition_modal_exclusive_pure,
};

#[test]
fn bounded_nav_history_enforces_cap_and_back_navigation() {
    assert_eq!(
        BoundedNavHistory::new(ArenaScreen::MainMenu, 0),
        Err(GuiBoundsError::ZeroHistoryCap)
    );
    assert_eq!(
        BoundedNavHistory::new(ArenaScreen::MainMenu, MAX_NAV_HISTORY_CAP + 1),
        Err(GuiBoundsError::HistoryCapTooLarge {
            cap: MAX_NAV_HISTORY_CAP + 1,
            max: MAX_NAV_HISTORY_CAP,
        })
    );

    let mut nav = BoundedNavHistory::new(ArenaScreen::MainMenu, 3).expect("valid cap");
    // Same-screen navigation is a no-op.
    nav.navigate_to(ArenaScreen::MainMenu);
    assert!(nav.back_stack.is_empty());

    nav.navigate_to(ArenaScreen::MultiplayerLobby);
    nav.navigate_to(ArenaScreen::Deckbuilder);
    nav.navigate_to(ArenaScreen::MulliganModal);
    nav.navigate_to(ArenaScreen::LiveTabletop);

    assert!(nav.is_within_cap());
    assert_eq!(nav.back_stack.len(), 3);
    assert_eq!(nav.current, ArenaScreen::LiveTabletop);
    assert_eq!(
        nav.back_stack,
        vec![
            ArenaScreen::MultiplayerLobby,
            ArenaScreen::Deckbuilder,
            ArenaScreen::MulliganModal,
        ]
    );
    assert_eq!(nav.go_back(), Some(ArenaScreen::MulliganModal));
    assert_eq!(nav.current, ArenaScreen::MulliganModal);
    assert_eq!(bounded_push_len_pure(5, 3), 3);
    assert_eq!(bounded_push_len_pure(usize::MAX, 4), 4);
}

#[test]
fn modal_mutex_and_focus_ring_wraparound_hold() {
    let mut mutex = GuiModalMutexState::new();
    assert_eq!(mutex.active(), GuiModalKind::None);
    assert!(mutex.validate_exclusive().is_ok());

    mutex.open(GuiModalKind::Settings);
    assert_eq!(mutex.active(), GuiModalKind::Settings);
    assert!(mutex.validate_exclusive().is_ok());

    mutex.open(GuiModalKind::Inspector);
    assert_eq!(mutex.active(), GuiModalKind::Inspector);
    assert!(mutex.validate_exclusive().is_ok());

    mutex.close();
    assert_eq!(mutex.active(), GuiModalKind::None);

    // Corrupted multi-bit mask fails exclusivity check and resets cleanly on transition.
    assert!(!is_modal_mask_exclusive_pure(0b00011));
    assert!(!is_modal_mask_exclusive_pure(0b10_0000));
    let repaired = transition_modal_exclusive_pure(0b11_1111, GuiModalKind::DeckPicker);
    assert!(is_modal_mask_exclusive_pure(repaired));

    assert_eq!(focus_ring_step_pure(0, 0, true), None);
    assert_eq!(
        focus_ring_step_checked(0, 0, false),
        Err(GuiBoundsError::ZeroFocusItems)
    );
    assert_eq!(focus_ring_step_pure(0, 4, true), Some(1));
    assert_eq!(focus_ring_step_pure(3, 4, true), Some(0));
    assert_eq!(focus_ring_step_pure(0, 4, false), Some(3));
    assert_eq!(focus_ring_step_pure(usize::MAX, 4, true), Some(0));
}
