# G140 Tabletop Audio Haptics QA

Integration QA report for `crates/ef-tabletop-audio-haptics`, implemented in
`crates/ef-tabletop-audio-haptics/tests/g140_tabletop_audio_haptics_qa_tests.rs`.

## Scope

1. **Haptic impulse clamping, reduced ceiling, and cooldown throttling**:
   - Verifies `clamp_haptic_pulse_pure` enforces `BPS_SCALE`,
     `REDUCED_HAPTICS_CEILING_BPS`, and `MAX_HAPTIC_DURATION_MS`.
   - Verifies `clamp_haptic_cooldown_ms_pure`, `try_emit_haptic_pulse_pure` mute
     suppression, cooldown rate-limiting, clock-rollback fail-closed protection,
     and `compute_haptic_pulse` accessibility toggles.
2. **SFX polyphony pool bounds, priority stealing, and expiry**:
   - Confirms `BoundedSfxPolyphonyPool` caps into `1..=MAX_SFX_POLYPHONY_CAP`,
     drops equal-priority requests when full, steals strictly lower-priority
     slots for higher-priority requests, reclaims expired slots, conserves total
     request counts, and produces deterministic `sfx_pool_digest` values.
3. **Skip accessibility, auto-pass throttling, and thunder delay**:
   - Verifies `AutoPassTickThrottle` suppresses routine skipped phases and
     cooldown spam while critical interrupts cut through at full `BPS_SCALE`.
   - Verifies monotonic `compute_thunder_delay_ms` capped at
     `MAX_THUNDER_DISTANCE_M` and bounded `pan_for_profile` gains across all
     spatial profiles.
4. **Deterministic director digest, JSON round-trip, and validation**:
   - Confirms identical `digest_fnv1a64()` and `snapshot()` outputs across
     repeated runs and JSON round-trips, fail-closed `TimeRegression` and config
     validation errors, and deterministic `showcase_tabletop_audio_haptics()`.
