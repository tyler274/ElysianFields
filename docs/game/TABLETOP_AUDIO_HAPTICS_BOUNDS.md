# Tabletop Audio Haptics Pulse Bounds & SFX Polyphony Cap

Pure-integer, zero-Bevy, `wasm32`-clean haptic envelope safety bounds and SFX
polyphony pool helpers in `ef-tabletop-audio-haptics::haptic_pulse_and_sfx_polyphony_bounds`.

## Design Invariants

- **Haptic intensity & duration bounds**: `clamp_haptic_pulse_pure` enforces
  `duration_ms <= 500` ms and clamps low/high frequency intensity to
  `REDUCED_HAPTICS_CEILING_BPS` (`4_000` bps) under `reduced_haptics` or
  `BPS_SCALE` (`10_000` bps) otherwise.
- **Cooldown throttle & clock-rollback safety**: `try_emit_haptic_pulse_pure`
  clamps cooldowns to `40..=5_000` ms, suppresses pulses when muted, and fails
  closed on premature repeats or backward clock jumps.
- **Bounded SFX polyphony with priority stealing**: `BoundedSfxPolyphonyPool`
  enforces `active_count <= cap` (`1..=32`), expires finished voices first,
  steals only a strictly lower-priority active voice when saturated, and drops
  lower-or-equal priority requests cleanly.
- **Formal verification**: Two unconditional `#[cfg(kani)]` harnesses prove
  haptic bounds/cooldown throttling and polyphony cap/strict priority stealing.
