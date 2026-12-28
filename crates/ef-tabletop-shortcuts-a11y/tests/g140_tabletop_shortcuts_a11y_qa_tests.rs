//! Tabletop Shortcuts, Focus Ring Navigation & 0ms Skip Accessibility QA (G140.35).
//!
//! Verifies:
//! - Hotkey conflict detection on `BindingMap::default_arena()`, live rebind rejection,
//!   invalid modifier/slot guards, idempotent rebind, reset digest parity, and pure
//!   chord-packing / collision guards.
//! - Eight-sector radial focus ring wraparound (`next`/`prev` bijections), deadzone
//!   rejection, extreme `i32` stick deflection safety, and disabled-sector masking.
//! - Screen-reader ARIA live queue `0ms` skip-delay invariant, priority ordering
//!   (`Assertive` before `Polite`), deduplication window, bounded eviction, `flush_immediate`,
//!   and polite cooldown throttling.
//! - Colorblind mana palette WCAG AA/AAA parity across all 5 presets and deterministic
//!   `TabletopShortcutsA11yBundle` JSON round-trip digest stability.

use ef_tabletop_shortcuts_a11y::{
    AnnouncementPriority, AriaLiveThrottle, BindingMap, ColorblindMode, DEFAULT_ARIA_COOLDOWN_MS,
    EXPECTED_MANA_SWATCH_COUNT, EnqueueOutcome, GamepadRadialMenu, KeyChord, KeyCode,
    MAX_ARIA_COOLDOWN_MS, MIN_ARIA_COOLDOWN_MS, MOD_ALL_MASK, MOD_CTRL, MOD_SHIFT, RadialSector,
    ScreenReaderQueue, ShortcutAction, ShortcutsA11yError, TabletopShortcutsA11yBundle,
    aria_emit_allowed_pure, audit_all_colorblind_palettes, clamp_aria_cooldown_ms_pure,
    is_keybind_conflict_pure, pack_chord_pure, queue_slot_within_cap_pure,
    showcase_tabletop_shortcuts_a11y, verify_binding_map_unique,
};

#[test]
fn hotkey_conflict_detection_live_rebind_and_modifier_validation() {
    let mut map = BindingMap::default_arena();
    let baseline_digest = map.digest_u64();
    let count = verify_binding_map_unique(&map).expect("default map has zero conflicts");
    assert!(count >= 20);

    // Rebinding Undo onto PassPriority's existing chord must fail with BindingConflict.
    let pass_chord = map
        .chord_for(ShortcutAction::PassPriority)
        .expect("PassPriority has default chord");
    let conflict = map
        .rebind(ShortcutAction::Undo, pass_chord)
        .expect_err("colliding chord must fail closed");
    assert!(matches!(
        conflict,
        ShortcutsA11yError::BindingConflict {
            existing_action: ShortcutAction::PassPriority,
            requested_action: ShortcutAction::Undo,
            ..
        }
    ));

    // Rebinding an action onto its own current chord is non-conflicting.
    assert_eq!(
        map.rebind(ShortcutAction::PassPriority, pass_chord)
            .expect("self-rebind succeeds"),
        Some(pass_chord)
    );

    // Invalid modifiers and out-of-range hand slots fail closed.
    let bad_mod_chord = KeyChord::with_modifiers(KeyCode::KeyA, !MOD_ALL_MASK);
    assert!(matches!(
        map.rebind(ShortcutAction::Undo, bad_mod_chord),
        Err(ShortcutsA11yError::InvalidModifiers { .. })
    ));
    assert!(matches!(
        map.rebind(
            ShortcutAction::PlayHandSlot(0),
            KeyChord::with_modifiers(KeyCode::KeyU, MOD_CTRL | MOD_SHIFT)
        ),
        Err(ShortcutsA11yError::InvalidHandSlot { slot: 0 })
    ));
    assert!(matches!(
        map.rebind(
            ShortcutAction::PlayHandSlot(10),
            KeyChord::with_modifiers(KeyCode::KeyU, MOD_CTRL | MOD_SHIFT)
        ),
        Err(ShortcutsA11yError::InvalidHandSlot { slot: 10 })
    ));

    // Free chord rebind mutates digest cleanly; reset restores baseline digest exactly.
    let free_chord = KeyChord::with_modifiers(KeyCode::KeyZ, MOD_CTRL | MOD_SHIFT);
    let _prev = map
        .rebind(ShortcutAction::Undo, free_chord)
        .expect("free chord rebind succeeds");
    assert_eq!(map.action_for_chord(free_chord), Some(ShortcutAction::Undo));
    assert_ne!(map.digest_u64(), baseline_digest);
    assert!(verify_binding_map_unique(&map).is_ok());

    map.reset_to_default();
    assert_eq!(map.digest_u64(), baseline_digest);
    assert!(verify_binding_map_unique(&map).is_ok());

    // Pure chord helper invariants.
    let packed = pack_chord_pure(b'K', MOD_CTRL | 0xF0);
    assert_eq!(packed, pack_chord_pure(b'K', MOD_CTRL));
    assert!(!is_keybind_conflict_pure(packed, 10, packed, 10));
    assert!(is_keybind_conflict_pure(packed, 10, packed, 11));
    assert!(!is_keybind_conflict_pure(packed, 10, packed ^ 1, 11));
}

#[test]
fn radial_focus_ring_wrap_deadzone_and_bounds() {
    assert_eq!(RadialSector::ALL.len(), 8);
    assert_eq!(RadialSector::NorthWest.next(), RadialSector::North);
    assert_eq!(RadialSector::North.prev(), RadialSector::NorthWest);

    for (idx, &sector) in RadialSector::ALL.iter().enumerate() {
        assert_eq!(sector.index(), idx);
        assert_eq!(sector.next().prev(), sector);
        assert_eq!(sector.prev().next(), sector);
        assert!(sector.center_degrees() < 360);
    }

    let mut menu = GamepadRadialMenu::default_arena();
    menu.validate().expect("default radial menu is valid");

    // Inside deadzone yields None.
    assert_eq!(GamepadRadialMenu::sector_from_stick(0, 0, 250), None);
    assert_eq!(GamepadRadialMenu::sector_from_stick(100, -100, 250), None);
    assert_eq!(menu.action_for_stick(0, 0, 250), None);

    // All 8 cardinal/diagonal vectors, large deflections, and extreme i32 corners
    // resolve deterministically with zero arithmetic overflow.
    for (x, y) in [
        (0, 1000),
        (1000, 1000),
        (1000, 0),
        (1000, -1000),
        (0, -1000),
        (-1000, -1000),
        (-1000, 0),
        (-1000, 1000),
        (1_000_000, 1_000_000),
        (-1_000_000, -1_000_000),
    ] {
        let sector = GamepadRadialMenu::sector_from_stick(x, y, 200);
        assert!(sector.is_some(), "deflection ({x}, {y}) must map to sector");
    }

    assert_eq!(
        GamepadRadialMenu::sector_from_stick(i32::MIN, i32::MIN, 200),
        Some(RadialSector::SouthWest)
    );
    assert_eq!(
        GamepadRadialMenu::sector_from_stick(i32::MAX, i32::MAX, 200),
        Some(RadialSector::NorthEast)
    );
    assert_eq!(
        GamepadRadialMenu::sector_from_stick(i32::MIN, i32::MAX, 200),
        Some(RadialSector::NorthWest)
    );
    assert_eq!(
        GamepadRadialMenu::sector_from_stick(i32::MAX, i32::MIN, 200),
        Some(RadialSector::SouthEast)
    );
    assert_eq!(
        GamepadRadialMenu::sector_from_stick(i32::MIN, 0, i32::MAX),
        Some(RadialSector::West)
    );
    assert_eq!(
        GamepadRadialMenu::sector_from_stick(i32::MIN, i32::MIN, i32::MIN),
        Some(RadialSector::SouthWest)
    );

    // Cardinal North maps to North and respects enabled/disabled toggle.
    let north_action = menu.action_for_stick(0, 1000, 200);
    assert!(north_action.is_some());
    menu.set_sector_enabled(RadialSector::North, false);
    assert_eq!(menu.action_for_stick(0, 1000, 200), None);
    menu.set_sector_enabled(RadialSector::North, true);
    assert_eq!(menu.action_for_stick(0, 1000, 200), north_action);
}

#[test]
fn screen_reader_queue_zero_ms_skip_priority_dedup_and_eviction() {
    assert!(matches!(
        ScreenReaderQueue::new(0, 500),
        Err(ShortcutsA11yError::InvalidQueueCapacity)
    ));

    let mut queue = ScreenReaderQueue::new(3, 1_000).expect("valid bounded queue");
    assert!(queue.is_empty());

    // Initial polite cue enqueues cleanly; duplicate inside window deduplicates.
    assert!(matches!(
        queue.enqueue(AnnouncementPriority::Polite, "turn", "Your turn", 100),
        EnqueueOutcome::Enqueued { .. }
    ));
    assert_eq!(
        queue.enqueue(AnnouncementPriority::Polite, "turn", "Your turn", 500),
        EnqueueOutcome::Deduplicated
    );
    // Same cue after dedup window expires is accepted again.
    assert!(matches!(
        queue.enqueue(AnnouncementPriority::Polite, "turn", "Your turn", 1_500),
        EnqueueOutcome::Enqueued { .. }
    ));

    // Fill remaining slot with Assertive, then verify Assertive evicts oldest Polite.
    assert!(matches!(
        queue.enqueue(
            AnnouncementPriority::Assertive,
            "priority",
            "Respond to spell",
            1_510
        ),
        EnqueueOutcome::Enqueued { .. }
    ));
    assert_eq!(queue.len(), 3);
    assert!(matches!(
        queue.enqueue(
            AnnouncementPriority::Assertive,
            "timer",
            "10 seconds left",
            1_520
        ),
        EnqueueOutcome::EvictedOldest { .. }
    ));
    assert_eq!(queue.len(), 3);

    // 0ms immediate flush drains Assertive strictly before Polite with skip_delay_ms == 0.
    let flushed = queue.flush_immediate();
    assert!(queue.is_empty());
    assert_eq!(flushed.len(), 3);
    assert_eq!(flushed[0].priority, AnnouncementPriority::Assertive);
    assert_eq!(flushed[1].priority, AnnouncementPriority::Assertive);
    assert_eq!(flushed[2].priority, AnnouncementPriority::Polite);
    for cue in &flushed {
        assert_eq!(cue.skip_delay_ms, 0, "0ms skip accessibility invariant");
    }

    // All-Assertive full queue rejects incoming Polite announcement cleanly.
    let mut full_assertive = ScreenReaderQueue::new(2, 100).expect("valid queue");
    let _ = full_assertive.enqueue(AnnouncementPriority::Assertive, "a", "One", 1);
    let _ = full_assertive.enqueue(AnnouncementPriority::Assertive, "b", "Two", 2);
    assert_eq!(
        full_assertive.enqueue(AnnouncementPriority::Polite, "p", "Low", 3),
        EnqueueOutcome::DroppedLowPriority
    );
    assert_eq!(full_assertive.len(), 2);

    // Throttle clamps cooldown bounds, blocks polite spam, and never blocks Assertive.
    assert_eq!(clamp_aria_cooldown_ms_pure(0), MIN_ARIA_COOLDOWN_MS);
    assert_eq!(
        clamp_aria_cooldown_ms_pure(DEFAULT_ARIA_COOLDOWN_MS),
        DEFAULT_ARIA_COOLDOWN_MS
    );
    assert_eq!(clamp_aria_cooldown_ms_pure(u64::MAX), MAX_ARIA_COOLDOWN_MS);
    let mut throttle = AriaLiveThrottle::new(500);
    assert!(throttle.try_emit(100, false));
    assert!(!throttle.try_emit(200, false));
    assert!(throttle.try_emit(200, true));
    assert!(throttle.try_emit(600, false));
    assert_eq!(throttle.emitted_count, 3);
    assert_eq!(throttle.throttled_count, 1);
    assert!(aria_emit_allowed_pure(10, 0, 10_000, true, true));
    assert!(queue_slot_within_cap_pure(2, 3));
    assert!(!queue_slot_within_cap_pure(3, 3));
    assert!(!queue_slot_within_cap_pure(0, 0));
}

#[test]
fn colorblind_palette_wcag_parity_and_showcase_bundle_roundtrip() {
    let reports = audit_all_colorblind_palettes().expect("all 5 palettes pass WCAG gates");
    assert_eq!(reports.len(), 5);
    for report in &reports {
        assert_eq!(report.swatch_count, EXPECTED_MANA_SWATCH_COUNT);
        assert_eq!(report.distinct_glyph_count, EXPECTED_MANA_SWATCH_COUNT);
        assert!(report.all_meet_wcag_aa);
        assert_ne!(report.palette_digest, 0);
        if report.mode == ColorblindMode::HighContrast {
            assert!(report.all_meet_wcag_aaa);
        }
    }

    let bundle = showcase_tabletop_shortcuts_a11y();
    let json = bundle.to_json().expect("bundle serializes to JSON");
    let decoded = TabletopShortcutsA11yBundle::from_json(&json).expect("bundle deserializes");
    assert_eq!(decoded.digest_u64(), bundle.digest_u64());
}
