#![forbid(unsafe_code)]
//! QA tests for keyboard/gamepad bindings, duplicate/conflict rebinding guards,
//! AccessKit/a11y colorblind contrast parity, polite/assertive ARIA throttling,
//! and determinism in `ef-tabletop-shortcuts-a11y`.

use ef_tabletop_shortcuts_a11y::{
    AnnouncementPriority, AriaLiveThrottle, BindingMap, ColorblindMode, ColorblindPalette,
    EnqueueOutcome, GamepadRadialMenu, KeyChord, KeyCode, MOD_ALT, MOD_CTRL, MOD_SHIFT,
    RadialSector, Rgb, ScreenReaderQueue, ShortcutAction, ShortcutsA11yError, WcagLevel,
    audit_all_colorblind_palettes, meets_wcag_aa, meets_wcag_aaa, verify_binding_map_unique,
    wcag_contrast_ratio_x100, wcag_level,
};

#[test]
fn gamepad_radial_rebind_rejects_invalid_slot_and_preserves_determinism() {
    let mut menu_a = GamepadRadialMenu::default_arena();
    let mut menu_b = GamepadRadialMenu::default_arena();
    assert_eq!(menu_a.digest_u64(), menu_b.digest_u64());

    let baseline = menu_a.digest_u64();
    assert!(matches!(
        menu_a.rebind_sector(RadialSector::North, ShortcutAction::PlayHandSlot(0), "Bad"),
        Err(ShortcutsA11yError::InvalidHandSlot { slot: 0 })
    ));
    assert!(matches!(
        menu_a.rebind_sector(
            RadialSector::South,
            ShortcutAction::PlayHandSlot(11),
            "TooHigh"
        ),
        Err(ShortcutsA11yError::InvalidHandSlot { slot: 11 })
    ));
    assert_eq!(menu_a.digest_u64(), baseline);

    menu_a
        .rebind_sector(RadialSector::East, ShortcutAction::Undo, "Undo Action")
        .expect("valid rebind");
    menu_b
        .rebind_sector(RadialSector::East, ShortcutAction::Undo, "Undo Action")
        .expect("valid rebind");
    assert_eq!(menu_a.digest_u64(), menu_b.digest_u64());
    assert_ne!(menu_a.digest_u64(), baseline);
    assert_eq!(
        menu_a.action_for_stick(1000, 0, 200),
        Some(ShortcutAction::Undo)
    );
}

#[test]
fn binding_map_conflict_guard_and_display_strings_are_pure_ascii() {
    let mut map = BindingMap::default_arena();
    assert!(verify_binding_map_unique(&map).is_ok());

    let chord = KeyChord::with_modifiers(KeyCode::KeyG, MOD_CTRL | MOD_ALT | MOD_SHIFT);
    assert!(chord.validate().is_ok());
    assert!(chord.display_string().is_ascii());

    let target_action = ShortcutAction::ToggleFullControl;
    let existing_chord = map
        .chord_for(target_action)
        .expect("default full control chord");
    assert!(matches!(
        map.rebind(ShortcutAction::Undo, existing_chord),
        Err(ShortcutsA11yError::BindingConflict {
            existing_action: ShortcutAction::ToggleFullControl,
            requested_action: ShortcutAction::Undo,
            ..
        })
    ));
    assert!(verify_binding_map_unique(&map).is_ok());
}

#[test]
fn rgb_wcag_levels_and_all_colorblind_palettes_hold_strict_parity() {
    let black = Rgb::from_hex("#000000").expect("black");
    let white = Rgb::from_hex("#FFFFFF").expect("white");
    assert_eq!(wcag_contrast_ratio_x100(black, white), 2100);
    assert_eq!(wcag_level(black, white), WcagLevel::AAA);
    assert!(meets_wcag_aa(black, white));
    assert!(meets_wcag_aaa(black, white));
    assert!(Rgb::from_hex("not-a-color").is_err());

    let mid_gray = Rgb::from_hex("#888888").expect("gray");
    assert!(!meets_wcag_aa(mid_gray, white));
    assert!(!meets_wcag_aaa(mid_gray, white));

    let reports = audit_all_colorblind_palettes().expect("all 5 modes pass");
    assert_eq!(reports.len(), 5);
    for report in &reports {
        let palette = ColorblindPalette::preset(report.mode);
        assert!(palette.validate().is_ok());
        if report.mode == ColorblindMode::HighContrast {
            assert!(report.all_meet_wcag_aaa);
        }
    }
}

#[test]
fn aria_throttle_and_queue_preserve_assertive_bypass_and_zero_ms_skip() {
    let mut throttle = AriaLiveThrottle::new(750);
    assert!(throttle.try_emit(0, false));
    assert!(!throttle.try_emit(749, false));
    assert!(throttle.try_emit(749, true));
    assert!(throttle.try_emit(750, false));
    assert_eq!(throttle.emitted_count, 3);
    assert_eq!(throttle.throttled_count, 1);

    // Zero-ms skip flush delivers assertive cues ahead of polite cues.
    let mut queue = ScreenReaderQueue::new(4, 250).expect("valid queue");
    assert!(matches!(
        queue.enqueue(AnnouncementPriority::Polite, "log", "Spell resolved", 100),
        EnqueueOutcome::Enqueued { .. }
    ));
    assert!(matches!(
        queue.enqueue(
            AnnouncementPriority::Assertive,
            "stack",
            "Priority held",
            110
        ),
        EnqueueOutcome::Enqueued { .. }
    ));
    let out = queue.flush_immediate();
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].priority, AnnouncementPriority::Assertive);
    assert_eq!(out[0].skip_delay_ms, 0);
    assert_eq!(out[1].priority, AnnouncementPriority::Polite);
    assert_eq!(out[1].skip_delay_ms, 0);
}
