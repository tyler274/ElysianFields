# Bevy WESL Gemstone Dispersion & Bounce Bounds

Module: `bevy_wesl_gemstone::gemstone_dispersion_and_bounce_bounds`

## Invariants

1. **Refractive index bounds (`1_000..=3_000` milli-IOR)**:
   - `clamp_gemstone_ior_milli_pure` and `validate_gemstone_ior_milli_pure` keep refractive index between vacuum (`1.000`) and `3.000`, with `DEFAULT_DIAMOND_IOR_MILLI = 2_417`.
2. **Abbe dispersion number bounds (`10..=100`)**:
   - `clamp_abbe_number_pure` and `validate_abbe_number_pure` bound Abbe number into `10..=100`.
   - `dispersion_spread_milli_pure` computes integer `(ior_milli - 1_000) / abbe_number` strictly inside `0..=200`.
3. **Internal reflection bounce cap (`1..=MAX_GEM_BOUNCES`)**:
   - Reuses `uniforms::{MAX_GEMSTONE_BOUNCES, DEFAULT_DESKTOP_BOUNCES, DEFAULT_WEBGL2_BOUNCES}` (`12` / `6`).
   - `clamp_gem_bounces_pure` and `validate_gem_bounces_pure` enforce bounded bounce counts with zero underflow or excess.

## Verification

- Integration tests cover extreme values, spread calculations, profile defaults, and optical bundle clamping.
- `GEMSTONE_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify IOR/Abbe/dispersion bounds and bounce-cap/profile invariants.
- The module enforces `#![forbid(unsafe_code)]`, pure integer math, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatibility.
