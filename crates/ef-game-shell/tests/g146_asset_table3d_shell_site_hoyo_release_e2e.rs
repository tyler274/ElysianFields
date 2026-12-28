#![forbid(unsafe_code)]

use ef_game_shell::{
    ALL_PANELS_MASK, FocusStackState, MAX_SHELL_FOCUS_DEPTH, MAX_SHELL_TOAST_QUEUE_CAP,
    ShellBoundsError, ShellOverlayState, ShellPanelSlot, admit_toasts_bounded_pure,
    clamp_focus_cap_pure, clamp_toast_queue_cap_pure, sanitize_ascii_ui_text,
    validate_panel_mask_pure,
};

#[test]
fn shell_ascii_sanitizer_strips_c1_zero_width_and_bidi_controls() {
    let raw = "Play\u{0085} \u{200B}Mode\u{202E} \u{00AD}\u{FEFF}\u{061C}\u{180E}\u{2066}OK\u{2069} \u{2014} 1\u{00D7}2";
    let clean = sanitize_ascii_ui_text(raw);
    assert!(clean.is_ascii());
    assert!(!clean.contains('\u{202E}'));
    assert!(!clean.contains('\u{200B}'));
    assert!(clean.contains("Play"));
    assert!(clean.contains("Mode"));
    assert!(clean.contains("OK - 1x2"));
}

#[test]
fn shell_panel_exclusion_focus_stack_and_toast_caps_hold() {
    assert_eq!(
        validate_panel_mask_pure(ALL_PANELS_MASK | 0b1000_0000),
        Err(ShellBoundsError::UnknownPanelBit {
            mask: ALL_PANELS_MASK | 0b1000_0000,
        })
    );
    assert!(
        validate_panel_mask_pure(ShellPanelSlot::Settings.bit() | ShellPanelSlot::Pause.bit())
            .is_err()
    );

    let mut overlay = ShellOverlayState::open_only_pure(ShellPanelSlot::Settings);
    assert!(overlay.is_mutually_exclusive());
    overlay = overlay.toggle_panel_pure(ShellPanelSlot::Pause);
    assert_eq!(overlay.active_mask, ShellPanelSlot::Pause.bit());
    overlay = overlay.toggle_panel_pure(ShellPanelSlot::Pause);
    assert_eq!(overlay.active_mask, 0);

    assert_eq!(clamp_focus_cap_pure(usize::MAX), MAX_SHELL_FOCUS_DEPTH);
    assert_eq!(
        clamp_toast_queue_cap_pure(usize::MAX),
        MAX_SHELL_TOAST_QUEUE_CAP
    );

    let mut stack = FocusStackState::new(1);
    assert!(stack.pop_pure().is_err());
    stack = stack.push_pure().expect("first push");
    assert!(stack.push_pure().is_err());

    let (next_len, _admitted, dropped) =
        admit_toasts_bounded_pure(MAX_SHELL_TOAST_QUEUE_CAP, 10, MAX_SHELL_TOAST_QUEUE_CAP);
    assert!(next_len <= MAX_SHELL_TOAST_QUEUE_CAP);
    assert!(dropped > 0);
}
