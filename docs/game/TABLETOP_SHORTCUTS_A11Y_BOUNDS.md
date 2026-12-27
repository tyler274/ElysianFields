# Tabletop Shortcuts, ARIA Throttle & Colorblind Palette Parity

Module: `crates/ef-tabletop-shortcuts-a11y/src/keybind_conflict_and_focus_ring_bounds.rs`
Tests: `crates/ef-tabletop-shortcuts-a11y/tests/keybind_conflict_and_focus_ring_bounds_tests.rs`

Pure-integer, zero-Bevy (default features `[]`), `#![forbid(unsafe_code)]`,
`wasm32`-clean accessibility guards reusing existing `BindingMap`,
`ColorblindMode`, `ColorblindPalette`, `MOD_ALL_MASK`, `ManaColor`,
`wcag_contrast_ratio_x100`, `meets_wcag_aa`, `meets_wcag_aaa`, and `fnv1a_64`.

## Invariants

1. **Keybind Collision Detector**:
   - `pack_chord_pure` normalizes modifiers to `MOD_ALL_MASK`.
   - `is_keybind_conflict_pure` triggers strictly when two distinct actions
     share the same chord (self-rebind is never a conflict).
   - `verify_binding_map_unique` audits `BindingMap` for zero duplicate chords.
2. **ARIA Live-Region Throttle Bounds**:
   - Polite announcements enforce clamped cooldown `100..=10_000` ms.
   - Assertive alerts bypass polite cooldown so critical notices are never lost.
   - `queue_slot_within_cap_pure` enforces strict bounded queue admission.
3. **Colorblind Mana Palette Parity**:
   - All five `ColorblindMode` presets expose `5` distinct mana colors,
     `5` unique shape glyph tags, and pass WCAG `AA` (`>= 4.50:1`), with
     `HighContrast` passing WCAG `AAA` (`>= 7.00:1`).

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`KEYBIND_A11Y_BOUNDS_KANI_HARNESS_COUNT == 2`):

1. `verify_keybind_chord_uniqueness_and_conflict_guard`
2. `verify_aria_throttle_cooldown_and_wcag_bounds`
