#![forbid(unsafe_code)]

//! G144 QA verifying default keybind uniqueness, ARIA polite/assertive throttle
//! bounds, and colorblind palette parity across all five presets.

use ef_tabletop_shortcuts_a11y::{
    BindingMap, MAX_ARIA_COOLDOWN_MS, MIN_ARIA_COOLDOWN_MS, aria_emit_allowed_pure,
    audit_all_colorblind_palettes, clamp_aria_cooldown_ms_pure, is_keybind_conflict_pure,
    pack_chord_pure, verify_binding_map_unique,
};

#[test]
fn default_bindings_aria_throttle_and_colorblind_palettes_hold() {
    let default_map = BindingMap::default();
    let count = verify_binding_map_unique(&default_map).expect("default bindings conflict-free");
    assert!(count > 0);

    let c1 = pack_chord_pure(b'A', 1);
    assert!(is_keybind_conflict_pure(c1, 1, c1, 2));
    assert!(!is_keybind_conflict_pure(c1, 1, c1, 1));

    assert_eq!(clamp_aria_cooldown_ms_pure(0), MIN_ARIA_COOLDOWN_MS);
    assert_eq!(clamp_aria_cooldown_ms_pure(u64::MAX), MAX_ARIA_COOLDOWN_MS);
    assert!(aria_emit_allowed_pure(100, 0, 750, false, false));
    assert!(!aria_emit_allowed_pure(500, 100, 750, false, true));
    assert!(aria_emit_allowed_pure(500, 100, 750, true, true));

    let palettes = audit_all_colorblind_palettes().expect("all 5 palettes pass parity");
    assert_eq!(palettes.len(), 5);
}
