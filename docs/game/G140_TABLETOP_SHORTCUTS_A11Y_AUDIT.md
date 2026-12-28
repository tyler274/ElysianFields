# G140 Audit Report: `ef-tabletop-shortcuts-a11y`

## Scope

- Crate: `crates/ef-tabletop-shortcuts-a11y`
- Branch: `feat/g140-tabletop-shortcuts-a11y-audit` (off `de84ca84`)
- Source files audited in full (2,817 lines):
  - `src/bevy_plugin.rs` (530 lines)
  - `src/keybind_conflict_and_focus_ring_bounds.rs` (338 lines) - 2 zero-escape `#[kani::proof]` harnesses untouched
  - `src/lib.rs` (1,949 lines) - `#![forbid(unsafe_code)]`

## Findings and Fixes

1. **Zero-capacity and overfilled deserialized `ScreenReaderQueue` bypass (`src/lib.rs`)**
   - `ScreenReaderQueue::enqueue` only checked `if self.len() >= self.max_capacity` once and then pushed unconditionally, allowing a tampered deserialized queue with `max_capacity == 0` to grow without bound and an overfilled queue to stay above capacity.
   - Added an early `if self.max_capacity == 0` fail-closed drop returning `EnqueueOutcome::DroppedLowPriority` and changed the eviction guard from `if` to `while`.
   - Switched `ScreenReaderQueue::len` to `saturating_add`.

2. **Missing payload cap and validation in `TabletopShortcutsA11yBundle::from_json` (`src/lib.rs`)**
   - Added `MAX_A11Y_BUNDLE_JSON_BYTES = 1024 * 1024` rejecting oversized JSON strings before `serde_json::from_str`.
   - Validated `bundle.announcements.max_capacity > 0`, `bundle.radial_menu.validate()`, and `bundle.palette.validate()` post-deserialization.

3. **DRY FNV-1a helper reuse (`src/lib.rs`)**
   - Delegated private `hash_bytes` directly to `ef_core::digest::fnv1a_64_update` instead of re-implementing the FNV-1a loop inline.

4. **Accurate failing swatch reporting in `audit_colorblind_palette_parity` (`src/keybind_conflict_and_focus_ring_bounds.rs`)**
   - Tracked `min_mana` alongside `min_contrast_x100` so `KeybindA11yBoundsError::InsufficientContrast` reports the actual offending swatch instead of hardcoding `ManaColor::White`.

## Non-Blocking Observations

- All 3 `src/*.rs` files were already 100% pure ASCII with crate-root `#![forbid(unsafe_code)]`, zero gated tokens, and both zero-escape Kani harnesses untouched.
- `TabletopShortcutsA11yBundle::from_json` intentionally allows deserializing `BindingMap` conflicts so callers can run `detect_conflicts()` / `verify_binding_map_unique()`.

## Regression Tests

- Added `crates/ef-tabletop-shortcuts-a11y/tests/g140_tabletop_shortcuts_a11y_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering:
  - Tampered zero-capacity `ScreenReaderQueue` dropping both assertive and polite entries without pushing.
  - Tampered overfilled `ScreenReaderQueue` evicting back down to `max_capacity`.
  - `TabletopShortcutsA11yBundle::from_json` rejecting oversized payloads and zero-capacity announcements.

## Verification

- `cargo fmt -p ef-tabletop-shortcuts-a11y -- --check`: PASS
- `cargo clippy -j 2 -p ef-tabletop-shortcuts-a11y --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 0.99s)
- `cargo test -j 2 -p ef-tabletop-shortcuts-a11y --lib --tests --offline --locked`: PASS (39/39: 30 lib, 3 audit, 4 qa, 2 keybind_conflict_and_focus_ring_bounds_tests)
- `python3 scripts/check_wall.py`: PASS (3472 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`)
- Clean-room scan (`src/*.rs` + owned files): PASS (`CLEAN_ROOM_DIFF_OK files=4 src_checked=3 escapes=0`)
