//! Integration tests for modal panel mutual exclusion, focus-stack push/pop
//! symmetry, and bounded toast-queue admission in `ef-game-shell`.

use ef_game_shell::{
    DEFAULT_SHELL_FOCUS_CAP, DEFAULT_SHELL_TOAST_QUEUE_CAP, FocusStackState, MAX_SHELL_FOCUS_DEPTH,
    MAX_SHELL_TOAST_QUEUE_CAP, SHELL_BOUNDS_KANI_HARNESS_COUNT, ShellBoundsError,
    ShellOverlayState, ShellPanelSlot, admit_toasts_bounded_pure, clamp_focus_cap_pure,
    clamp_toast_queue_cap_pure, validate_panel_mask_pure,
};

#[test]
fn modal_panel_mutual_exclusion_holds_across_transitions() {
    assert_eq!(SHELL_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(validate_panel_mask_pure(0), Ok(0));
    assert_eq!(
        validate_panel_mask_pure(ShellPanelSlot::Settings.bit()),
        Ok(ShellPanelSlot::Settings.bit())
    );
    assert_eq!(
        validate_panel_mask_pure(0b1000_0000),
        Err(ShellBoundsError::UnknownPanelBit { mask: 0b1000_0000 })
    );
    let both = ShellPanelSlot::Settings.bit() | ShellPanelSlot::Pause.bit();
    assert_eq!(
        validate_panel_mask_pure(both),
        Err(ShellBoundsError::MultiplePanelsOpen { mask: both })
    );

    let mut overlay = ShellOverlayState::close_all_pure();
    assert!(overlay.is_mutually_exclusive());
    assert_eq!(overlay.open_count(), 0);

    overlay = overlay.toggle_panel_pure(ShellPanelSlot::Settings);
    assert!(overlay.is_mutually_exclusive());
    assert_eq!(overlay.active_mask, ShellPanelSlot::Settings.bit());

    overlay = overlay.toggle_panel_pure(ShellPanelSlot::Glossary);
    assert!(overlay.is_mutually_exclusive());
    assert_eq!(overlay.active_mask, ShellPanelSlot::Glossary.bit());

    overlay = overlay.toggle_panel_pure(ShellPanelSlot::Glossary);
    assert!(overlay.is_mutually_exclusive());
    assert_eq!(overlay.open_count(), 0);
}

#[test]
fn focus_stack_symmetry_and_toast_queue_conservation_hold() {
    assert_eq!(clamp_focus_cap_pure(0), 1);
    assert_eq!(
        clamp_focus_cap_pure(DEFAULT_SHELL_FOCUS_CAP),
        DEFAULT_SHELL_FOCUS_CAP
    );
    assert_eq!(clamp_focus_cap_pure(usize::MAX), MAX_SHELL_FOCUS_DEPTH);

    let mut stack = FocusStackState::new(2);
    assert_eq!(stack.pop_pure(), Err(ShellBoundsError::FocusStackEmpty));
    stack = stack.push_pure().expect("depth 1 fits");
    stack = stack.push_pure().expect("depth 2 fits");
    assert_eq!(
        stack.push_pure(),
        Err(ShellBoundsError::FocusStackFull { depth: 2, cap: 2 })
    );
    stack = stack.pop_pure().expect("unwind to 1");
    stack = stack.pop_pure().expect("unwind to 0");
    assert_eq!(stack.depth, 0);

    assert_eq!(clamp_toast_queue_cap_pure(0), 1);
    assert_eq!(
        clamp_toast_queue_cap_pure(DEFAULT_SHELL_TOAST_QUEUE_CAP),
        DEFAULT_SHELL_TOAST_QUEUE_CAP
    );
    assert_eq!(
        clamp_toast_queue_cap_pure(usize::MAX),
        MAX_SHELL_TOAST_QUEUE_CAP
    );
    assert_eq!(admit_toasts_bounded_pure(6, 5, 8), (8, 2, 3));
    assert_eq!(admit_toasts_bounded_pure(0, 4, 8), (4, 4, 0));
    assert_eq!(admit_toasts_bounded_pure(99, 10, 8), (8, 0, 10));
}
