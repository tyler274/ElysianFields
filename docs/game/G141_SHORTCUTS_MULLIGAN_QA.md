# G141 Shortcuts, A11y & Mulligan QA (`ef-tabletop-shortcuts-a11y`, `ef-mulligan-keep-coach`)

## Scope

Integration QA covering keyboard/gamepad bindings, duplicate/conflict rebinding
guards, colorblind WCAG contrast parity, ARIA live-region throttle and `0 ms`
skip invariants, London Mulligan bottom-to-library conservation, and Commander
free-first-mulligan rules (zero runtime or `Cargo.toml` / `Cargo.lock` edits).

> Crate path note: no standalone `crates/ef-mulligan-coach` crate exists on
> disk. The mulligan coach implementation lives in
> `crates/ef-mulligan-keep-coach`.

## Verified Scenarios

### `crates/ef-tabletop-shortcuts-a11y/tests/g141_shortcuts_mulligan_qa.rs`

1. **`gamepad_radial_rebind_rejects_invalid_slot_and_preserves_determinism`**:
   - Invalid hand slots (`0`, `11`) fail closed with
     `ShortcutsA11yError::InvalidHandSlot` without altering menu digests.
   - Valid rebinds produce identical digests across independent menus and route
     cardinal stick vectors to the rebound action.

2. **`binding_map_conflict_guard_and_display_strings_are_pure_ascii`**:
   - Default binding map has zero conflicts (`verify_binding_map_unique`).
   - Full modifier chords format to pure ASCII.
   - Rebinding onto an occupied chord fails closed with
     `ShortcutsA11yError::BindingConflict`.

3. **`rgb_wcag_levels_and_all_colorblind_palettes_hold_strict_parity`**:
   - Black/white contrast equals `2100` (`21.0:1`, `WcagLevel::AAA`); invalid
     hex strings fail closed; low-contrast gray fails AA and AAA.
   - All 5 `ColorblindMode` presets validate cleanly; `HighContrast` passes
     WCAG AAA.

4. **`aria_throttle_and_queue_preserve_assertive_bypass_and_zero_ms_skip`**:
   - Polite cooldown suppresses rapid repeats while assertive alerts bypass.
   - `flush_immediate` drains `Assertive` strictly before `Polite` with
     `skip_delay_ms == 0`.

### `crates/ef-mulligan-keep-coach/tests/g141_mulligan_qa.rs`

1. **`free_first_commander_mulligan_and_competitive_london_progression`**:
   - 4-player Commander grants 1 free mulligan (draw 7, bottom 0), then
     progresses to bottoming 1, 2, ... cards.
   - `CompetitiveBo1` and `CompetitiveBo3` grant 0 free mulligans.
   - Rule-0 extra free mulligans clamp at `3` (max `4` total free), and
     `rule0_london_bottom_counts` saturates safely for `mulligans_taken = 255`.

2. **`london_bottom_picker_conserves_counts_protects_combo_and_is_deterministic`**:
   - Across `bottom_count` values `[0, 1, 2, 3, 7, 15]`, kept + bottom equals
     hand length (`check_bottom_count_conservation`), repeated calls produce
     identical plans, and lands plus declared combo pieces stay protected when
     bottoming `<= 2` cards.
   - Repeated `evaluate_commander_opening_hand` calls are identical.

## Observations

- No blocking bugs were discovered during QA expansion.
- Non-blocking note: reduced-motion focus-ring preferences live in
  `ef-ui-catalog::motion` / `ef-turn-phase-cinema-ux::flight`, while
  `ef-tabletop-shortcuts-a11y` owns keyboard/gamepad binding conflicts, radial
  sector routing, WCAG colorblind palettes, and `0 ms` skip ARIA queueing.
