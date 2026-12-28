#![forbid(unsafe_code)]

use ef_game_shell::{
    ALL_PANELS_MASK, ActiveModeSummary, DEFAULT_SHELL_FOCUS_CAP, DEFAULT_SHELL_TOAST_QUEUE_CAP,
    FocusStackState, GameModeState, MAX_SHELL_FOCUS_DEPTH, MAX_SHELL_TOAST_QUEUE_CAP,
    ShellBoundsError, ShellOverlayState, ShellPanelSlot, admit_toasts_bounded_pure,
    build_headless_shell_app, clamp_focus_cap_pure, clamp_toast_queue_cap_pure,
    sanitize_ascii_ui_text, validate_panel_mask_pure,
};

const ALL_SLOTS: [ShellPanelSlot; 5] = [
    ShellPanelSlot::Settings,
    ShellPanelSlot::Pause,
    ShellPanelSlot::Glossary,
    ShellPanelSlot::Social,
    ShellPanelSlot::RewardSummary,
];

#[test]
fn panel_mutex_exhaustive_bitmask_and_toggle_matrix_holds() {
    // Exhaustive u8 validation: only 0 and single known bits pass.
    for mask in 0..=u8::MAX {
        let res = validate_panel_mask_pure(mask);
        if mask == 0 {
            assert_eq!(res, Ok(0));
        } else if (mask & !ALL_PANELS_MASK) != 0 {
            assert_eq!(res, Err(ShellBoundsError::UnknownPanelBit { mask }));
        } else if mask.count_ones() > 1 {
            assert_eq!(res, Err(ShellBoundsError::MultiplePanelsOpen { mask }));
        } else {
            assert_eq!(res, Ok(mask));
        }
    }

    // Switching across every pair of panel slots maintains mutual exclusion.
    let mut overlay = ShellOverlayState::close_all_pure();
    for &first in &ALL_SLOTS {
        overlay = overlay.toggle_panel_pure(first);
        assert!(overlay.is_mutually_exclusive());
        assert_eq!(overlay.open_count(), 1);
        assert_eq!(overlay.active_mask, first.bit());

        for &second in &ALL_SLOTS {
            overlay = overlay.toggle_panel_pure(second);
            assert!(overlay.is_mutually_exclusive());
            if first == second {
                assert_eq!(overlay.open_count(), 0);
                // Re-open `first` so the inner loop keeps exercising switch-from-first.
                overlay = overlay.toggle_panel_pure(first);
            } else {
                assert_eq!(overlay.open_count(), 1);
                assert_eq!(overlay.active_mask, second.bit());
                overlay = overlay.toggle_panel_pure(first);
            }
        }

        // Toggling the active slot closes everything.
        overlay = overlay.toggle_panel_pure(first);
        assert_eq!(overlay.open_count(), 0);
    }
}

#[test]
fn focus_stack_and_toast_queue_conservation_hold_at_extremes() {
    assert_eq!(clamp_focus_cap_pure(0), 1);
    assert_eq!(
        clamp_focus_cap_pure(DEFAULT_SHELL_FOCUS_CAP),
        DEFAULT_SHELL_FOCUS_CAP
    );
    assert_eq!(clamp_focus_cap_pure(usize::MAX), MAX_SHELL_FOCUS_DEPTH);

    let mut stack = FocusStackState::new(MAX_SHELL_FOCUS_DEPTH);
    for expected in 1..=MAX_SHELL_FOCUS_DEPTH {
        stack = stack.push_pure().expect("push within max depth");
        assert_eq!(stack.depth, expected);
    }
    assert_eq!(
        stack.push_pure(),
        Err(ShellBoundsError::FocusStackFull {
            depth: MAX_SHELL_FOCUS_DEPTH,
            cap: MAX_SHELL_FOCUS_DEPTH,
        })
    );
    for expected in (0..MAX_SHELL_FOCUS_DEPTH).rev() {
        stack = stack.pop_pure().expect("pop back to base");
        assert_eq!(stack.depth, expected);
    }
    assert_eq!(stack.pop_pure(), Err(ShellBoundsError::FocusStackEmpty));

    assert_eq!(clamp_toast_queue_cap_pure(0), 1);
    assert_eq!(
        clamp_toast_queue_cap_pure(DEFAULT_SHELL_TOAST_QUEUE_CAP),
        DEFAULT_SHELL_TOAST_QUEUE_CAP
    );
    assert_eq!(
        clamp_toast_queue_cap_pure(usize::MAX),
        MAX_SHELL_TOAST_QUEUE_CAP
    );

    // Exhaustive conservation check across representative queue/incoming/cap tuples.
    for cap in [0_usize, 1, 8, DEFAULT_SHELL_TOAST_QUEUE_CAP, usize::MAX] {
        let eff_cap = clamp_toast_queue_cap_pure(cap);
        for prior in [0_usize, 1, eff_cap / 2, eff_cap, eff_cap.saturating_add(5)] {
            for incoming in [0_usize, 1, 3, eff_cap, eff_cap.saturating_add(10)] {
                let (next_len, admitted, dropped) = admit_toasts_bounded_pure(prior, incoming, cap);
                assert!(next_len <= eff_cap);
                assert_eq!(admitted.saturating_add(dropped), incoming);
                let clamped_prior = prior.min(eff_cap);
                assert_eq!(clamped_prior.saturating_add(admitted), next_len);
            }
        }
    }
}

#[test]
fn headless_shell_boot_and_ascii_sanitizer_invariants() {
    let mut app = build_headless_shell_app();
    app.update();

    let mode = *app
        .world()
        .resource::<bevy::state::state::State<GameModeState>>()
        .get();
    assert_eq!(mode, GameModeState::ParlorCarHub);

    let summary = app.world().resource::<ActiveModeSummary>();
    assert!(summary.title.is_ascii());
    assert!(summary.accessible_description.is_ascii());
    assert!(summary.status_note.is_ascii());

    let sanitized = sanitize_ascii_ui_text("Ready \u{2014} \u{201c}Parlor Car\u{201d}");
    assert!(sanitized.is_ascii());
    assert!(!sanitized.is_empty());
}
