# G140 Deep Audit: `ef-mobile-touch-shell`

## Scope
Deep code, logic, security, arithmetic, and clean-room audit of all 15 source files under `crates/ef-mobile-touch-shell/src/`.

## Findings and Fixes

1. **`src/trig.rs`** (High - overflow & precision):
   - `cos_bps(ddeg)` computed `sin_bps(ddeg + 900)`, which panicked in debug / wrapped in release when `ddeg > i32::MAX - 900`. Reduced modulo `FULL_CIRCLE_DDEG` before adding `900`.
   - `distance_px` squared `i64` deltas with `saturating_mul`, silently saturating at `i64::MAX` for large coordinate spans. Switched to `u128` squaring of `dx.unsigned_abs()` / `dy.unsigned_abs()`.
   - Replaced non-ASCII degree symbols in comments with ASCII `deg`.

2. **`src/layout.rs`** (High - `u32` overflow panics):
   - `compute_responsive_layout` multiplied `safe_h` / `safe_w` by percentages in `u32` (`safe_h * 22 / 100`, etc.), overflowing for viewports above ~100M px. Added `pct_u32` performing widening `u64` math across all four breakpoints.

3. **`src/gesture.rs`** (Medium - sign wrap & tampered-config panics):
   - `try_classify_swipe_up` cast `dt_ms` from `u64` to `i64` directly, turning durations `> i64::MAX` negative and emitting negative upward swipe velocities. Replaced with `i64::try_from(...).unwrap_or(i64::MAX)`.
   - Added `safe_zoom_bounds()` and clamped `pinch_smoothing_bps` / `smoothed` before `u32` conversion so deserialized invalid configs cannot panic in `.clamp` or wrap negative values.

4. **`src/camera.rs`** (Medium - deserialized-bound panics):
   - `set_pan_clamped` negated `self.max_pan_{x,y}_px` directly (panics on `i32::MIN`). Clamped with `.max(0)`.
   - Added `safe_zoom_bounds()` to keep `apply_gesture`, `release_long_press_zoom`, `set_target_zoom_bps`, `step_towards_target`, and `reset` panic-free on inverted deserialized bounds.

5. **`src/bevy_plugin.rs`** (Medium - non-finite float conversion):
   - Guarded `bevy_touch_to_shell_event` (`touch.position.{x,y}`) and `route_touch_inputs` (`elapsed_secs_f64() * 1000.0`) with `.is_finite()` so `NaN`/`Inf` deterministically map to `0` instead of saturating to `i32::MAX` / `u64::MAX`.

6. **`src/arena_touch_controls.rs`** (Medium - negation panic & precision):
   - `ExplainerDrawerController::apply` clamped `drag_detent_threshold_px` with `.max(0)` and used `.saturating_neg()` to avoid debug panic on `i32::MIN`.
   - `squared_distance` switched to `unsigned_abs()` in `u64` to avoid silent `i64::MAX` saturation per axis.

7. **`src/touch_gesture_and_safe_area_bounds.rs`** (Medium - `i32` wrap panic):
   - Replaced `as i32` casts in `clamp_rect_into_safe_area_pure` and `enforce_min_tap_target_pure` with `i32::try_from(...).unwrap_or(i32::MAX)` so huge `safe` rects cannot wrap `max_x`/`max_y` negative and panic in `.clamp`.

8. **`src/frame_pacer.rs` & `src/phase_ring.rs`** (Low - clean-room ASCII):
   - Replaced non-ASCII degree symbols in comments with ASCII `deg` / `deg C`.

## Proof & Re-use Verification
- Existing `#![forbid(unsafe_code)]` preserved across crate and audit tests.
- All 6 unconditional zero-escape proof harnesses intact (2 in `touch_gesture_and_safe_area_bounds.rs`, 2 in `arena_mobile_gestures.rs`, 2 in `arena_touch_controls.rs`).
- Reuses `ef_core::digest::fnv1a_64` via `src/digest.rs`.
- Added regression tests in `crates/ef-mobile-touch-shell/tests/g140_mobile_touch_shell_audit_tests.rs`.
