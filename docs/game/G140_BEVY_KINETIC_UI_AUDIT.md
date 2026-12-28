# G140 Bevy Kinetic UI Audit

Audit and hardening of `crates/bevy-kinetic-ui/src/` with focused regression
tests in `crates/bevy-kinetic-ui/tests/g140_bevy_kinetic_ui_audit_tests.rs`.

## Findings & Fixes

1. **Non-finite guards in spring and easing solvers (`src/spring.rs`)**:
   - Guarded `overshoot_ratio`, `damping_ratio_from_overshoot`, `settle_time_ms`,
     `SpringParams::from_stiffness_damping`, `SpringParams::from_overshoot_and_settle_ms`,
     `SpringParams::step_relative` (including `wd` floor and final output check),
     `exp_ease_out`, `cubic_bezier_eval`, and `shortest_angle_delta_deg` against
     `NaN`/`Inf` propagation.
2. **Non-finite guards in shader CPU evaluators (`src/uniforms.rs`)**:
   - Guarded `evaluate_skewed_uv`, `evaluate_halftone_drift`, and
     `evaluate_wipe_progress` against non-finite inputs and overflow.
3. **Bounded SFX queue and `elapsed_ms` overflow recovery (`src/camera.rs`)**:
   - Added `MAX_PENDING_SFX = 64` draining oldest entries on overflow in
     `CameraChoreographer::request_transition`.
   - Guarded `tr.elapsed_ms` against overflow on extreme `dt_secs` in `tick()`.
4. **Verified clean**:
   - All 7 `src/*.rs` files are 100% pure ASCII with `#![forbid(unsafe_code)]`,
     zero duplicate hash helpers, zero literal gated tokens, and intact
     zero-escape proofs in `spring_and_stagger_bounds.rs`.
