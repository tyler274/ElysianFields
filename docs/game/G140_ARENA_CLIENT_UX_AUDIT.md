# G140.384 `ef-arena-client-ux` Audit Report

## Scope
Audited all 13 modules in `crates/ef-arena-client-ux/src/` with zero `Cargo.toml`/`Cargo.lock` edits and zero modifications to existing zero-escape Kani harnesses (`draw_odds_and_autopass_ux.rs`).

## Findings & Fixes
1. **`src/combat_modal.rs`**:
   - **Signed `i32` overflow in `BlockerOrderEntry::remaining_toughness`**: Replaced `self.toughness - self.damage_marked` with `self.toughness.saturating_sub(self.damage_marked).max(0)`.
   - **Negative manual override phantom power & overflow in `BlockerOrderModal::compute_damage_preview`**: Clamped deserialized `manual_overrides` entries to `(*manual).max(0).min(remaining)`, switched `remaining -= assigned` and `remaining - trample_spillover` to `saturating_sub`, and switched `move_down` `idx + 1` to `idx.saturating_add(1)`.
2. **`src/targeting.rs`**:
   - **Signed `i32` overflow in `TargetingArrowDescriptor::bezier`**: Widened `dx`/`dy` computation to `i64` and used `mid_y.saturating_sub(arc_lift)` so extreme endpoint coordinates never panic.
   - **Duplicate legal targets in `TargetingOverlay::begin`**: Counted distinct `legal_targets` via `HashSet` when `!constraints.allow_duplicates` so duplicate entries cannot satisfy `min_targets` for an unconfirmable prompt.
   - **Symmetric fallback spread in `lookup_target_point`**: Computed `(fallback_index % 5) as i32` before subtracting `2` so large `usize` indices preserve `[-220, 220]` spread.
3. **`src/lobby_browser.rs`**:
   - **Character-count validation and password cap in `CreateRoomForm::build_request`**: Switched `name.len()` / `trimmed_password.len()` to `.chars().count()` to match documented character bounds and added a 128-character password upper bound.
4. **`src/state.rs`**:
   - **Tutor library cache leak across seat switch**: `ArenaClientUxState::sync_from_table_view` now calls `self.zone_drawer.end_tutor_search()` whenever `local_seat` changes.
   - **Toast cap enforcement on deserialized excess**: Changed `if self.toasts.len() >= MAX_UX_TOASTS` to `while` in `push_toast`.
5. **`src/showcase.rs`**:
   - Replaced 3 non-ASCII em-dashes in `type_line` strings with pure ASCII `" - "`.

## Clean Modules Verified
- `src/draw_odds_and_autopass_ux.rs`: Pure integer `u128` GCD-reduced hypergeometric calculator with `MAX_HYPERGEOM_POPULATION = 250`, zero floats, zero `unsafe`, and 2 intact zero-escape Kani harnesses (left untouched).
- `src/digest.rs`: Delegates to `ef_core::digest::fnv1a_64` (zero duplicate hash helpers).
- `src/error.rs`, `src/inspector.rs`, `src/lib.rs`, `src/phase_and_cz.rs`, `src/stack_priority.rs`, `src/zone_drawer.rs`: Pure ASCII, zero `unsafe`, zero `.unwrap()`/`.expect()`/`panic!`.

## Tests Added
- `crates/ef-arena-client-ux/tests/g140_arena_client_ux_audit_tests.rs` (4 tests covering combat overflow & negative manual override clamping, extreme Bezier coordinates & duplicate legal targets, UTF-8 character-count room validation & password cap, and seat-switch tutor purge & deserialized toast cap).
