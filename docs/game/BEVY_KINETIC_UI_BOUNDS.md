# Bevy Kinetic UI Spring and Stagger Bounds

This document summarizes the deterministic bounds enforced by
`bevy_kinetic_ui::spring_and_stagger_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Crate and module enforce `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown`.

2. **Spring Damping Ratio Clamping**
   - `clamp_damping_ratio_bps_pure` and `validate_damping_ratio_bps_pure`
     enforce `0 <= damping_bps <= 20_000`.
   - `classify_damping_regime_pure` maps basis points into `Undamped`,
     `Underdamped`, `CriticallyDamped` (`10_000`), and `Overdamped`.

3. **Stagger Delay & Sequence Duration Bounds**
   - `clamp_stagger_delay_ms_pure` and `validate_stagger_delay_ms_pure`
     enforce `0 <= delay_ms <= MAX_STAGGER_MS (500)`.
   - `checked_stagger_offset_ms_pure` uses `u32::checked_mul` and enforces
     `index * clamp(delay_ms) <= MAX_SEQUENCE_MS (10_000)`.
   - `clamped_stagger_offset_ms_pure` is monotonic in `index` and bounded by
     `MAX_SEQUENCE_MS`.

4. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_damping_ratio_and_stagger_delay_bounds`
     - `kani_stagger_sequence_duration_overflow_safe`
