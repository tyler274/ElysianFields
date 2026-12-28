# Bevy WESL Hair Strand and Roughness Bounds

Pure-integer, zero-float, `wasm32`-clean bounds module added to
`crates/bevy-wesl-hair/src/hair_strand_and_roughness_bounds.rs`.

## Scope and Constants

- Reuses `HAIR_UNIFORM_BYTES`, `HairPreset::ALL`, and `HairPermutation::ALL` from `bevy-wesl-hair`.
- Strand-count cap: `MIN_HAIR_STRANDS = 1`, `DEFAULT_HAIR_STRANDS = 16_384`, `MAX_HAIR_STRANDS = 262_144`.
- Longitudinal/azimuthal roughness (basis points): `MIN_ROUGHNESS_BPS = 100` (`0.01`), `MAX_ROUGHNESS_BPS = 10_000` (`1.00`).
- Cuticle scale shift angle (decidegrees): `MIN_CUTICLE_SHIFT_DECIDEG = -100` (`-10.0 deg`), `DEFAULT_CUTICLE_SHIFT_DECIDEG = -30`, `MAX_CUTICLE_SHIFT_DECIDEG = 100` (`+10.0 deg`).
- Zero floating-point math, zero unordered maps, zero wall-clock APIs, zero PRNG, `#![forbid(unsafe_code)]`.

## Guarantees

1. **Strand Cap & Allocation Conservation** (`clamp_hair_strand_count_pure`, `allocate_hair_strands_bounded_pure`):
   - Clamps `max_strands` into `[1, 262_144]` and `prior_active` into `[0, max_strands]`.
   - Always satisfies `admitted + culled == requested`, `prior_active + admitted == new_active`, and `new_active <= max_strands`.
2. **Roughness & Cuticle Shift Bounds** (`clamp_hair_params_pure`, `validate_hair_params`, `shifted_lobe_angle_decideg`):
   - Enforces `[100, 10_000]` bps on longitudinal and azimuthal roughness and `[-100, 100]` decidegrees on cuticle shift.
   - Fail-closed `validate_*` helpers return typed `HairBoundsError` on any out-of-range input.

## Kani Harnesses

Two unconditional, zero-escape `#[cfg(kani)]` proof harnesses:

- `proof_hair_strand_count_cap_and_allocation_bounds`
- `proof_hair_roughness_bps_and_cuticle_shift_bounds`
