# Bevy WESL Wetness Film, Contact-Angle, and Roughness Bounds

Clean-room specification for `crates/bevy-wesl-wetness/src/wetness_film_and_angle_bounds.rs`.

## Invariants

- **Rain wetness film thickness**: strictly clamped and validated within `0..=2_000` micrometers (default `1_000 um`).
- **Droplet contact angle**: strictly clamped and validated within `0..=1_800` decidegrees (`0.0..=180.0 deg`, default `900 ddeg`).
- **Roughness basis points**: clamped to `250..=10_000` (`MIN_ROUGHNESS_BPS` aligns with `WetnessOpticalConfig::film_roughness` lower bound `0.025`).
- **Monotonic modulation**: increasing `wetness_bps` (`0..=10_000`) produces a strictly non-increasing roughness output between `eff_dry` and `eff_wet <= eff_dry` using widening `u64` floor linear interpolation.
- **Shader-kind defaults**: `WetnessFilmBounds::for_shader_kind` maps each `WetnessShaderKind` to bounded defaults.
- **Determinism & hygiene**: `#![forbid(unsafe_code)]`, pure integer, zero floats, zero unordered maps, zero wall-clock reads, zero PRNG state, `wasm32`-clean, pure ASCII.

## Formal Harnesses

Two unconditional Kani harnesses with zero assumption-escape primitives (`WETNESS_BOUNDS_KANI_HARNESS_COUNT = 2`):

1. `kani_film_thickness_and_contact_angle_bounds`: proves range closure, idempotence, and validator equivalence for film thickness (microns) and droplet contact angle (decidegrees).
2. `kani_wetness_roughness_modulation_monotonic_and_bounded`: proves endpoint exactness, range closure, monotonic non-increasing roughness response as wetness rises, and `WetnessFilmBounds::new_clamped` validity.
