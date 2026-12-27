//! Integration QA tests for Arena GUI screen transitions, modal mutual exclusion,
//! focus-ring wraparound, navigation history caps, and deterministic showcase snapshots.

#![forbid(unsafe_code)]

use ef_arena_gui_state::{
    ArenaGuiShowcaseReport, ArenaGuiState, ArenaScreen, ArenaUiInput, BoundedNavHistory,
    DEFAULT_NAV_HISTORY_CAP, GuiBoundsError, GuiModalKind, GuiModalMutexState, InspectorState,
    MAX_ACTION_LOG_ENTRIES, MAX_NAV_HISTORY_CAP, MAX_TOASTS, bounded_push_len_pure,
    focus_ring_step_checked, focus_ring_step_pure, is_modal_mask_exclusive_pure, modal_bit_pure,
    run_arena_gui_state_showcase, run_arena_gui_state_showcase_json,
    transition_modal_exclusive_pure,
};

const ALL_MODALS: [GuiModalKind; 6] = [
    GuiModalKind::None,
    GuiModalKind::Mulligan,
    GuiModalKind::Settings,
    GuiModalKind::Inspector,
    GuiModalKind::DeckPicker,
    GuiModalKind::MatchSummary,
];

#[test]
fn modal_mutex_exhaustive_bitmask_and_transition_matrix() {
    for mask in 0..=u8::MAX {
        let valid_bits = (mask & !0b1_1111) == 0;
        let expected = valid_bits && mask.count_ones() <= 1;
        assert_eq!(
            is_modal_mask_exclusive_pure(mask),
            expected,
            "mutex check mismatch for mask 0x{mask:02x}"
        );
    }

    let mut mutex = GuiModalMutexState::new();
    assert_eq!(mutex.active(), GuiModalKind::None);
    assert!(mutex.validate_exclusive().is_ok());

    for &prev in &ALL_MODALS {
        for &next in &ALL_MODALS {
            let mask = transition_modal_exclusive_pure(modal_bit_pure(prev), next);
            assert!(is_modal_mask_exclusive_pure(mask));
            assert_eq!(mask, modal_bit_pure(next));

            mutex.open(prev);
            mutex.open(next);
            assert_eq!(mutex.active(), next);
            assert!(mutex.validate_exclusive().is_ok());
        }
    }

    mutex.close();
    assert_eq!(mutex.active(), GuiModalKind::None);
    assert!(mutex.validate_exclusive().is_ok());
}

#[test]
fn bounded_nav_history_eviction_and_focus_ring_wraparound() {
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

    let mut nav = BoundedNavHistory::new(ArenaScreen::MainMenu, 3).expect("nav");
    nav.navigate_to(ArenaScreen::MainMenu);
    assert!(nav.back_stack.is_empty());

    let sequence = [
        ArenaScreen::MultiplayerLobby,
        ArenaScreen::MulliganModal,
        ArenaScreen::LiveTabletop,
        ArenaScreen::MatchSummary,
    ];
    for screen in sequence {
        nav.navigate_to(screen);
        assert!(nav.is_within_cap());
        assert!(nav.back_stack.len() <= 3);
    }
    assert_eq!(nav.current, ArenaScreen::MatchSummary);
    assert_eq!(nav.go_back(), Some(ArenaScreen::LiveTabletop));
    assert_eq!(nav.go_back(), Some(ArenaScreen::MulliganModal));
    assert_eq!(nav.go_back(), Some(ArenaScreen::MultiplayerLobby));
    assert_eq!(nav.go_back(), None);

    assert_eq!(bounded_push_len_pure(0, DEFAULT_NAV_HISTORY_CAP), 1);
    assert_eq!(
        bounded_push_len_pure(usize::MAX, DEFAULT_NAV_HISTORY_CAP),
        DEFAULT_NAV_HISTORY_CAP
    );

    // Focus-ring wraparound invariants.
    assert_eq!(focus_ring_step_pure(0, 0, true), None);
    assert_eq!(
        focus_ring_step_checked(0, 0, false),
        Err(GuiBoundsError::ZeroFocusItems)
    );
    assert_eq!(focus_ring_step_pure(0, 1, true), Some(0));
    assert_eq!(focus_ring_step_pure(0, 1, false), Some(0));
    assert_eq!(focus_ring_step_pure(4, 5, true), Some(0));
    assert_eq!(focus_ring_step_pure(0, 5, false), Some(4));
    assert!(focus_ring_step_pure(usize::MAX, 7, true).is_some_and(|i| i < 7));
    for idx in 0..8usize {
        let next = focus_ring_step_pure(idx, 8, true).expect("step fwd");
        assert_eq!(focus_ring_step_pure(next, 8, false), Some(idx));
    }
}

#[test]
fn gui_state_transitions_inspector_precedence_and_queue_caps() {
    let mut state = ArenaGuiState::default();
    assert_eq!(state.screen, ArenaScreen::MainMenu);

    let _ = state.apply(ArenaUiInput::SetPlayerName("Stelle".to_owned()));
    let _ = state.apply(ArenaUiInput::ClickPlaySoloVsBots);
    assert_eq!(state.screen, ArenaScreen::MultiplayerLobby);

    // Pinned card always overrides hovered card in the inspector.
    let mut inspector = InspectorState::default();
    assert_eq!(inspector.active_card_id(), None);
    inspector.hovered_card_id = Some(10);
    assert_eq!(inspector.active_card_id(), Some(10));
    inspector.pinned_card_id = Some(20);
    assert_eq!(inspector.active_card_id(), Some(20));
    inspector.pinned_card_id = None;
    assert_eq!(inspector.active_card_id(), Some(10));

    // Repeated invalid/toggle actions keep toast and action log queues bounded.
    for _ in 0..32 {
        let _ = state.apply(ArenaUiInput::ClickStartMatch);
    }
    assert!(state.toasts.len() <= MAX_TOASTS);
    assert!(state.action_log.len() <= MAX_ACTION_LOG_ENTRIES);

    // PressEscape clears pinned card cleanly.
    let _ = state.apply(ArenaUiInput::TogglePinCard(42));
    assert_eq!(state.inspector.pinned_card_id, Some(42));
    let _ = state.apply(ArenaUiInput::PressEscape);
    assert_eq!(state.inspector.pinned_card_id, None);
}

#[test]
fn showcase_determinism_and_json_roundtrip() {
    let r1 = run_arena_gui_state_showcase();
    let r2 = run_arena_gui_state_showcase();
    assert_eq!(r1, r2);
    assert!(r1.london_mulligan_verified);
    assert!(r1.target_cancel_verified);
    assert!(r1.action_log_count <= MAX_ACTION_LOG_ENTRIES);

    let json = run_arena_gui_state_showcase_json().expect("showcase json");
    assert!(json.is_ascii());
    let restored: ArenaGuiShowcaseReport = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(restored, r1);
}
