# GemCAD Index-Gear, Snell/Dispersion & Intaglio Relief Bounds

Module: `crates/bevy-gemcut-core/src/gemcad_optics_and_intaglio_relief_bounds.rs`

Pure-integer, zero-float, zero-`unsafe`, `wasm32`-clean optical and symmetry
bounds complementing the floating-point raytracer without touching
`formal_proofs.rs`.

## Guarantees

1. **Index-Gear & Symmetry Bounds**: Accepts strictly gears `{64, 96, 120}`
   with positive exact divisors and deterministic sorted expansion in `1..=gear`.
2. **Snell Critical Angle & Dispersion Fire**: Pure-integer piecewise-linear
   `snell_critical_angle_mdeg_pure` (`16_601..=90_000` mdeg) and
   `dispersion_fire_bps_pure` (`0..=10_000` bps).
3. **Intaglio Relief & Optical Ascendancy**: Enforces `200 um` structural wall
   floor and `2_500 um` max carving depth, reuses `IntaglioMode`, and bounds
   optical ascendancy strictly within `0..=10_000` bps.

## Formal Proof Harnesses

- `proof_index_gear_and_symmetry_fold_exact` (zero escapes)
- `proof_snell_dispersion_and_ascendancy_bounded` (zero escapes)
