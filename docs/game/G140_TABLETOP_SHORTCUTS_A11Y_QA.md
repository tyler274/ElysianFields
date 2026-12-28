# G140 Tabletop Shortcuts and Accessibility QA

Integration test suite in
`crates/ef-tabletop-shortcuts-a11y/tests/g140_tabletop_shortcuts_a11y_qa_tests.rs`
covering keyboard shortcut conflict detection, radial focus ring navigation,
screen-reader queue `0ms` skip accessibility invariants, and colorblind mana
palette WCAG parity.

## Coverage Summary

| Test | Scope | Verified Invariant |
| --- | --- | --- |
| `hotkey_conflict_detection_live_rebind_and_modifier_validation` | `BindingMap`, `pack_chord_pure`, `is_keybind_conflict_pure` | Default map conflict-free; colliding rebinds return `BindingConflict`; invalid modifiers/hand slots fail closed; reset restores exact digest |
| `radial_focus_ring_wrap_deadzone_and_bounds` | `RadialSector`, `GamepadRadialMenu` | 8-sector cyclic bijection (`next`/`prev` wraparound); deadzone returns `None`; documented `-1000..=1000` and `+/-1_000_000` deflections safe; disabled sector suppresses action |
| `screen_reader_queue_zero_ms_skip_priority_dedup_and_eviction` | `ScreenReaderQueue`, `AriaLiveThrottle` | Zero capacity rejected; deduplication window; Assertive preempts Polite; `flush_immediate` drains Assertive before Polite with `skip_delay_ms == 0`; cooldown bounds `[100, 10_000]` ms |
| `colorblind_palette_wcag_parity_and_showcase_bundle_roundtrip` | `audit_all_colorblind_palettes`, `TabletopShortcutsA11yBundle` | All 5 presets provide 5 distinct mana colors/glyphs and pass WCAG AA (`HighContrast` passes AAA); showcase JSON round-trip preserves exact digest |

## Follow-Up Finding

- `GamepadRadialMenu::sector_from_stick` (`crates/ef-tabletop-shortcuts-a11y/src/lib.rs:769`) computes `x * x + y * y` in signed `i64`. Extreme out-of-contract inputs such as `(i32::MIN, i32::MIN)` overflow `i64` in debug builds (fixable with `u128` or saturating `u64` arithmetic in a separate production-code PR).
