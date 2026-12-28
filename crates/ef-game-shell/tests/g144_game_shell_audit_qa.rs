#![forbid(unsafe_code)]

use ef_game_shell::{
    ALL_PANELS_MASK, FocusStackState, GameModeState, MAX_SHELL_FOCUS_DEPTH,
    MAX_SHELL_TOAST_QUEUE_CAP, ShellBoundsError, ShellErrorLog, ShellOverlayState, ShellPanelSlot,
    admit_toasts_bounded_pure, clamp_focus_cap_pure, clamp_toast_queue_cap_pure,
    sanitize_ascii_ui_text, validate_panel_mask_pure,
};

#[test]
fn shell_panel_mutual_exclusion_and_focus_stack_fail_closed() {
    assert_eq!(
        validate_panel_mask_pure(ALL_PANELS_MASK + 1),
        Err(ShellBoundsError::UnknownPanelBit {
            mask: ALL_PANELS_MASK + 1,
        })
    );
    let two_panels = ShellPanelSlot::Settings.bit() | ShellPanelSlot::Pause.bit();
    assert_eq!(
        validate_panel_mask_pure(two_panels),
        Err(ShellBoundsError::MultiplePanelsOpen { mask: two_panels })
    );

    let overlay = ShellOverlayState::open_only_pure(ShellPanelSlot::Glossary);
    assert!(overlay.is_mutually_exclusive());
    assert_eq!(overlay.open_count(), 1);
    let closed = overlay.toggle_panel_pure(ShellPanelSlot::Glossary);
    assert_eq!(closed.open_count(), 0);

    assert_eq!(clamp_focus_cap_pure(0), 1);
    assert_eq!(clamp_focus_cap_pure(usize::MAX), MAX_SHELL_FOCUS_DEPTH);
    let stack = FocusStackState::new(1);
    assert_eq!(stack.pop_pure(), Err(ShellBoundsError::FocusStackEmpty));
    let pushed = stack.push_pure().expect("first push ok");
    assert_eq!(
        pushed.push_pure(),
        Err(ShellBoundsError::FocusStackFull { depth: 1, cap: 1 })
    );
}

#[test]
fn toast_queue_and_error_log_bounds_and_ascii_sanitization_hold() {
    assert_eq!(clamp_toast_queue_cap_pure(0), 1);
    assert_eq!(
        clamp_toast_queue_cap_pure(usize::MAX),
        MAX_SHELL_TOAST_QUEUE_CAP
    );
    let (new_len, admitted, dropped) = admit_toasts_bounded_pure(5, 10, 8);
    assert_eq!(new_len, 8);
    assert_eq!(admitted, 3);
    assert_eq!(dropped, 7);

    let dirty = "Hub\u{0000}\u{0085}\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2060}\u{FEFF}!";
    let clean = sanitize_ascii_ui_text(dirty);
    assert!(clean.bytes().all(|b| (0x20..=0x7E).contains(&b)));
    assert!(!clean.contains('\u{202E}'));

    let mut log = ShellErrorLog::default();
    for i in 0..300 {
        log.push(format!("err-{i}-\u{202E}-{}", "x".repeat(2_000)));
    }
    assert!(log.0.len() <= 256);
    assert!(log.0.iter().all(|entry| entry.len() <= 1_024));
    assert!(
        log.0
            .iter()
            .all(|entry| entry.bytes().all(|b| (0x20..=0x7E).contains(&b)))
    );

    assert_eq!(
        GameModeState::ALL.first().copied(),
        Some(GameModeState::ParlorCarHub)
    );
    assert_eq!(
        GameModeState::ParlorCarHub.prev(),
        GameModeState::DormantClinicCartridge
    );
    assert_eq!(
        GameModeState::DormantClinicCartridge.next(),
        GameModeState::ParlorCarHub
    );
}
