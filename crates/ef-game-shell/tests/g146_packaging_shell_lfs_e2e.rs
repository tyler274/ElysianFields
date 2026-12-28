#![forbid(unsafe_code)]
//! G146 game shell overlay mutual-exclusion, focus stack bounds, mode cycling,
//! and pure-ASCII invisible/bidi UI sanitization E2E suite for `ef-game-shell`.

use ef_game_shell::{
    FocusStackState, GameModeState, ShellBoundsError, ShellOverlayState, ShellPanelSlot,
    sanitize_ascii_ui_text, validate_panel_mask_pure,
};

#[test]
fn g146_shell_sanitize_strips_c1_zero_width_and_bidi_without_question_marks() {
    let raw = "Stelle\u{200B} \u{202E}ok\u{0085}\u{00AD}\u{FEFF}!";
    let clean = sanitize_ascii_ui_text(raw);
    assert_eq!(clean, "Stelle ok!");
    assert!(clean.is_ascii());
    assert!(!clean.contains('?'));
}

#[test]
fn g146_shell_modes_overlays_and_focus_stack_stay_bounded() {
    let mut mode = GameModeState::ParlorCarHub;
    for _ in 0..GameModeState::ALL.len() {
        assert!(mode.display_title().is_ascii());
        mode = mode.next();
    }
    assert_eq!(mode, GameModeState::ParlorCarHub);
    assert_eq!(mode.prev().next(), mode);

    let open = ShellOverlayState::open_only_pure(ShellPanelSlot::Settings);
    assert!(open.is_mutually_exclusive());
    assert_eq!(open.open_count(), 1);
    assert!(matches!(
        validate_panel_mask_pure(ShellPanelSlot::Settings.bit() | ShellPanelSlot::Pause.bit()),
        Err(ShellBoundsError::MultiplePanelsOpen { .. })
    ));
    assert!(matches!(
        validate_panel_mask_pure(0b1000_0000),
        Err(ShellBoundsError::UnknownPanelBit { .. })
    ));

    let stack = FocusStackState::new(1);
    assert_eq!(stack.pop_pure(), Err(ShellBoundsError::FocusStackEmpty));
    let full = stack.push_pure().expect("push 1");
    assert!(matches!(
        full.push_pure(),
        Err(ShellBoundsError::FocusStackFull { depth: 1, cap: 1 })
    ));
    assert_eq!(full.pop_pure().expect("pop 1").depth, 0);
}
