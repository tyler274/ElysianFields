# Raytraced Audio Bevy Bounce and Absorption Bounds

This document summarizes the deterministic bounds enforced by
`ef_raytraced_audio_bevy::ray_bounce_and_absorption_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Crate and module enforce `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Reuses `bevy_binaural_dsp::MAX_EARLY_TAPS`.

2. **Ray-Bounce Depth Clamping**
   - `clamp_bounce_depth_pure` and `validate_bounce_depth_pure` enforce
     `0 <= depth <= MAX_BOUNCE_DEPTH (16)` (default `4`).

3. **Absorption Basis-Point Clamping**
   - `clamp_absorption_bps_pure` and `validate_absorption_bps_pure` enforce
     `0 <= absorption_bps <= 10_000`.

4. **Monotonic Reflection Energy Attenuation**
   - `reflect_energy_bps_pure` computes overflow-safe integer reflection:
     `floor(incident * (10_000 - clamp(absorption_bps)) / 10_000)`.
   - `attenuate_multi_bounce_energy_pure` guarantees non-increasing energy
     across clamped bounce counts (`final <= incident`).

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_bounce_depth_and_absorption_bps_bounds`
     - `kani_reflection_energy_monotonic_attenuation`
