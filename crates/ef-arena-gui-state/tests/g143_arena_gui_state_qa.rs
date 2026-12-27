//! G143.31 QA suite for `ef-arena-gui-state`:
//! - Bounded navigation history cap validation, eviction, and back-stack ordering
//! - Modal mutual exclusion masks & transition invariants
//! - Keyboard focus-ring wraparound safety across empty, single, and large rings
//! - Deterministic `run_arena_gui_state_showcase()` report parity

#![forbid(unsafe_code)]

use ef_arena_gui_state::{
    ArenaScreen, BoundedNavHistory, GuiBoundsError, GuiModalKind, MAX_NAV_HISTORY_CAP,
    VALID_MODAL_MASK, bounded_push_len_pure, focus_ring_step_checked, focus_ring_step_pure,
    is_modal_mask_exclusive_pure, modal_bit_pure, run_arena_gui_state_showcase,
    transition_modal_exclusive_pure,
};

#[test]
fn nav_history_enforces_caps_and_evicts_oldest_entries() {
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
    assert_eq!(bounded_push_len_pure(usize::MAX, 16), 16);

    let mut history = BoundedNavHistory::new(ArenaScreen::MainMenu, 3).expect("valid cap");
    history.navigate_to(ArenaScreen::MainMenu); // duplicate no-op
    assert!(history.back_stack.is_empty());

    history.navigate_to(ArenaScreen::Deckbuilder);
    history.navigate_to(ArenaScreen::MultiplayerLobby);
    history.navigate_to(ArenaScreen::MulliganModal);
    history.navigate_to(ArenaScreen::LiveTabletop);
    assert_eq!(history.back_stack.len(), 3);
    assert_eq!(history.current, ArenaScreen::LiveTabletop);
    assert_eq!(
        history.back_stack,
        vec![
            ArenaScreen::Deckbuilder,
            ArenaScreen::MultiplayerLobby,
            ArenaScreen::MulliganModal,
        ]
    );

    assert_eq!(history.go_back(), Some(ArenaScreen::MulliganModal));
    assert_eq!(history.go_back(), Some(ArenaScreen::MultiplayerLobby));
    assert_eq!(history.go_back(), Some(ArenaScreen::Deckbuilder));
    assert_eq!(history.go_back(), None);
}

#[test]
fn modal_mutex_and_focus_ring_wraparound_preserve_bounds() {
    let mut mask = modal_bit_pure(GuiModalKind::None);
    assert!(is_modal_mask_exclusive_pure(mask));
    for modal in [
        GuiModalKind::Mulligan,
        GuiModalKind::Settings,
        GuiModalKind::Inspector,
        GuiModalKind::DeckPicker,
        GuiModalKind::MatchSummary,
        GuiModalKind::None,
    ] {
        mask = transition_modal_exclusive_pure(mask, modal);
        assert!(is_modal_mask_exclusive_pure(mask));
    }

    assert!(!is_modal_mask_exclusive_pure(0b0_0011));
    assert!(!is_modal_mask_exclusive_pure(!VALID_MODAL_MASK));

    assert_eq!(focus_ring_step_pure(0, 0, true), None);
    assert_eq!(
        focus_ring_step_checked(0, 0, false),
        Err(GuiBoundsError::ZeroFocusItems)
    );
    assert_eq!(focus_ring_step_pure(0, 1, true), Some(0));
    assert_eq!(focus_ring_step_pure(0, 1, false), Some(0));
    assert_eq!(focus_ring_step_pure(usize::MAX, 5, true), Some(1));
    assert_eq!(focus_ring_step_pure(0, 5, false), Some(4));
    assert_eq!(focus_ring_step_pure(4, 5, true), Some(0));
}

#[test]
fn gui_state_showcase_is_deterministic() {
    let a = run_arena_gui_state_showcase();
    let b = run_arena_gui_state_showcase();
    assert_eq!(a, b);
    assert!(a.london_mulligan_verified);
    assert!(a.target_cancel_verified);
    assert!(a.attackers_confirmed > 0);
    assert!(a.deck_catalog_count > 0);
}
