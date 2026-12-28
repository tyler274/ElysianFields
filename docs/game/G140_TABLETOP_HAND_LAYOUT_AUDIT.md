# G140 Tabletop Hand Layout Audit

Audit and hardening pass on `crates/ef-tabletop-hand-layout/src/`:

- **Spring non-finite self-healing**: Hardened `bevy_plugin.rs::HandCardSpringLift::step` to self-heal non-finite `target_lift_y`, `current_lift_y`, `velocity_y`, `stiffness`, and `damping`, reject non-finite step outputs, and guard `Transform` translation/rotation writes against `NaN`/`Inf`.
- **Rejected drag guard**: Updated `bevy_plugin.rs::on_hand_card_drag_start` so `spring.dragged`, `target_lift_y`, and `last_dragged_card_id` only update when `begin_drag` succeeds (unplayable cards no longer lift into a false dragged state).
- **Overflow-safe integer geometry**: Widened subtraction/multiplication in `drag.rs::PlayZoneBounds::find_snap_target` and `drag.rs::compute_bezier_control` to `i64` with saturation/clamping, and widened hover neighbor-push math in `layout.rs::compute_hand_fan` to `i64` + saturating operations.
- **Verified invariants**: Confirmed zero non-ASCII bytes across `src/*.rs`, symmetric fan arc/tilt for odd and even hands, empty/oversized hand clamping (`<= MAX_HAND_CARDS`), and zero-escape Kani harnesses in `arena_fan_polish.rs` and `hand_fan_overlap_and_hit_bounds.rs`.
