# `bevy-kinetic-ui` Transitions, Spring Easing, and Reduced-Motion QA

Integration QA summary for `crates/bevy-kinetic-ui/tests/g140_bevy_kinetic_ui_qa_tests.rs`.

## Verified Invariants

- **Spring easing convergence and damping bounds**: verifies integer damping regime classification (`Undamped`, `Underdamped`, `CriticallyDamped`, `Overdamped`), `damping_ratio_from_overshoot` / `overshoot_ratio` round-trip, finite `settle_time_ms`, `SpringScalar` and `SpringVec3` convergence at 60 Hz without NaN, exact easing endpoints (`exp_ease_out`, `cubic_bezier_eval`), and shortest-arc angle wraparound.
- **Reduced-motion instant-snap and stagger caps**: verifies all three clean-room style presets (`PunkCutout`, `PainterlySerif`, `StickerOrbit`) snap immediately to landing shots under `MotionMode::ReducedMotion` with zero flash inversion and `wipe_progress == 1.0`; verifies scalar/Vec3 instant snap, `REDUCED_MOTION_SPEED_SCALE` backdrop drift scaling, and overflow-safe `MAX_STAGGER_MS` / `MAX_SEQUENCE_MS` sequence bounds.
- **Skewed UV and SFX clamping**: confirms `evaluate_skewed_uv` linearity and finiteness, and verifies `UiSfxEvent::new` clamps extreme and non-finite pan/intensity inputs into valid ranges (`pan` in `[-1.0, 1.0]`, `intensity` in `[0.0, 1.0]`).
