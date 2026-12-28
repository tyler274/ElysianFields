#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-tabletop-shortcuts-a11y`:
//! keybind collision detection, chord packing bounds, and ARIA cooldown clamp.

use ef_tabletop_shortcuts_a11y::{
    DEFAULT_ARIA_COOLDOWN_MS, MAX_ARIA_COOLDOWN_MS, MIN_ARIA_COOLDOWN_MS, is_keybind_conflict_pure,
    pack_chord_pure,
};

#[test]
fn keybind_chords_detect_conflicts_and_cooldown_bounds_stay_ordered() {
    let c1 = pack_chord_pure(b'P', 0);
    let c2 = pack_chord_pure(b'P', 1);
    assert_ne!(c1, c2);
    assert!(is_keybind_conflict_pure(c1, 1, c1, 2));
    assert!(!is_keybind_conflict_pure(c1, 1, c1, 1));
    assert!(!is_keybind_conflict_pure(c1, 1, c2, 2));
    const {
        assert!(MIN_ARIA_COOLDOWN_MS <= DEFAULT_ARIA_COOLDOWN_MS);
        assert!(DEFAULT_ARIA_COOLDOWN_MS <= MAX_ARIA_COOLDOWN_MS);
    }
}
