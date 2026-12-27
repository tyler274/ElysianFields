//! Integration tests for
//! `ef_tabletop_shortcuts_a11y::keybind_conflict_and_focus_ring_bounds`.

use ef_tabletop_shortcuts_a11y::{
    AriaLiveThrottle, BindingMap, ColorblindMode, DEFAULT_ARIA_COOLDOWN_MS,
    EXPECTED_MANA_SWATCH_COUNT, KEYBIND_A11Y_BOUNDS_KANI_HARNESS_COUNT, MAX_ARIA_COOLDOWN_MS,
    MIN_ARIA_COOLDOWN_MS, MOD_CTRL, aria_emit_allowed_pure, audit_all_colorblind_palettes,
    clamp_aria_cooldown_ms_pure, is_keybind_conflict_pure, pack_chord_pure,
    queue_slot_within_cap_pure, verify_binding_map_unique,
};

#[test]
fn keybind_collision_detector_verifies_default_arena_map() {
    assert_eq!(KEYBIND_A11Y_BOUNDS_KANI_HARNESS_COUNT, 2);

    let map = BindingMap::default_arena();
    let count = verify_binding_map_unique(&map).expect("default Arena map is conflict-free");
    assert!(count >= 20);

    let chord = pack_chord_pure(b'F', MOD_CTRL | 0xF0);
    assert_eq!(chord, pack_chord_pure(b'F', MOD_CTRL));
    assert!(!is_keybind_conflict_pure(chord, 1, chord, 1));
    assert!(is_keybind_conflict_pure(chord, 1, chord, 2));
    assert!(!is_keybind_conflict_pure(chord, 1, chord + 1, 2));
}

#[test]
fn aria_live_throttle_and_colorblind_palettes_meet_bounds() {
    assert_eq!(clamp_aria_cooldown_ms_pure(0), MIN_ARIA_COOLDOWN_MS);
    assert_eq!(
        clamp_aria_cooldown_ms_pure(DEFAULT_ARIA_COOLDOWN_MS),
        DEFAULT_ARIA_COOLDOWN_MS
    );
    assert_eq!(clamp_aria_cooldown_ms_pure(u64::MAX), MAX_ARIA_COOLDOWN_MS);

    let mut throttle = AriaLiveThrottle::new(500);
    assert!(throttle.try_emit(1_000, false));
    assert!(!throttle.try_emit(1_200, false));
    assert!(throttle.try_emit(1_200, true));
    assert!(throttle.try_emit(1_500, false));
    assert_eq!(throttle.emitted_count, 3);
    assert_eq!(throttle.throttled_count, 1);

    assert!(aria_emit_allowed_pure(100, 0, 500, true, true));
    assert!(queue_slot_within_cap_pure(3, 4));
    assert!(!queue_slot_within_cap_pure(4, 4));
    assert!(!queue_slot_within_cap_pure(0, 0));

    let reports = audit_all_colorblind_palettes().expect("all 5 palettes pass WCAG gates");
    assert_eq!(reports.len(), 5);
    for report in &reports {
        assert_eq!(report.swatch_count, EXPECTED_MANA_SWATCH_COUNT);
        assert_eq!(report.distinct_glyph_count, EXPECTED_MANA_SWATCH_COUNT);
        assert!(report.all_meet_wcag_aa);
        if report.mode == ColorblindMode::HighContrast {
            assert!(report.all_meet_wcag_aaa);
        }
    }
}
