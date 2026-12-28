# Mobile Touch Safe-Area Insets and Gesture Bounds

Pure-integer, zero-Bevy default module in
`crates/ef-mobile-touch-shell/src/touch_gesture_and_safe_area_bounds.rs`.

## Guarantees

1. **Android/iOS notch safe-area clamping (`clamp_safe_area_and_viewport_pure`)**:
   - Reuses `SafeAreaInsets::clamped_to`, `ScreenRect`, and `digest::fnv1a_64`.
   - Clamps viewport edges to signed `i32` pixel bounds and ensures
     `left + right <= vw`, `top + bottom <= vh`, and a non-negative `safe_rect`
     origin inside the viewport.
2. **Minimum 44 px tap-target enforcement (`enforce_min_tap_target_pure`)**:
   - Reuses `MIN_THUMB_TARGET_PX` (`44`).
   - Expands undersized hitboxes around their center and clamps them wholly
     inside `safe_rect` (saturating to `safe_rect` when narrower than 44 px).
3. **Drag-to-cast deadzone hysteresis & swipe velocity bounds**:
   - `DragCastHysteresisConfig::normalized` guarantees
     `cancel_px <= engage_px <= cast_commit_px` and `min_vel <= max_vel`.
   - `step_drag_cast_hysteresis_pure` holds `Idle`/`Dragging` across the
     `[cancel_px, engage_px)` deadband and fails closed (`RejectVelocity`) on
     `dt_ms == 0` or velocities below `min_swipe_velocity_px_per_sec`.
4. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_safe_area_and_tap_target_contained`
   - `prove_drag_hysteresis_and_swipe_velocity_bounded`
