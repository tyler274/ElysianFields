# G140 Tabletop HUD UX Audit

Scope: `crates/ef-tabletop-hud-ux/src/`

## Findings and Hardening Changes

1. **Undo-stack rollback & history bound in `AutoTapPlanner` (`autotapper.rs`)**:
   - `preview_cost` previously pushed an undo snapshot before calling `solve_preview` and did not pop it on failure, polluting undo history with duplicate checkpoints after unpayable costs.
   - Fixed to pop the snapshot when `solve_preview` returns `Err`.
   - Added `MAX_AUTOTAP_HISTORY` (`64`) and drained oldest entries inside `push_snapshot` to bound memory across long matches.

2. **Overflow-proof `PixelRect::fits_within` & `render_ascii_bar` (`odds_overlay.rs`)**:
   - `PixelRect::fits_within` previously compared saturating `right()`/`bottom()` against viewport dimensions, allowing overflowing rectangles (`x = u32::MAX, width = 10` on `vp.width = u32::MAX`) to pass.
   - Fixed to use `checked_add`.
   - Switched `render_ascii_bar` arithmetic to `saturating_mul` / `saturating_add`.

3. **Pure-ASCII bounded HUD labels/errors & match reset (`bevy_plugin.rs`)**:
   - Added `MAX_HUD_TEXT_BYTES` (`256`) and internal `sanitize_ascii_bounded(raw, max_bytes)` mapping control/non-ASCII characters to `'?'` with safe truncation; applied to `last_error`, `HudActionErrorEvent.message`, contextual hint banners, and grouped stack badges.
   - Added `TabletopHudUxState::reset_for_new_match(&mut self)` to clear match-scoped stack, grouping, auto-tap, and error state while preserving the player's `guidance_mode`.

4. **Saturating counter (`grouping.rs`)**:
   - Switched `sub_bucket_count += 1` to `saturating_add(1)`.

## Verified Clean

- Zero non-ASCII bytes across all files in `crates/ef-tabletop-hud-ux/src/`.
- Zero floating-point arithmetic, zero unchecked string slicing, and zero production `.unwrap()`/`.expect()`/`panic!`.
- Every Bevy UI `Node` child attaches under a `Node` parent (zero `B0004` warnings).

## Regression Tests

- `crates/ef-tabletop-hud-ux/tests/g140_tabletop_hud_ux_audit_tests.rs`:
  - `autotapper_failed_preview_does_not_pollute_undo_stack_and_history_is_bounded`
  - `pixel_rect_fits_within_rejects_u32_overflow`
  - `bevy_hud_scrubs_non_ascii_bounds_text_resets_cleanly_and_avoids_b0004`
