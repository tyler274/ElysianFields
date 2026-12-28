# G140 Dynamic Rain Wetness and Lightning Sync QA

Integration QA suite added at
`crates/bevy-wesl-wetness/tests/g140_wesl_wetness_qa_tests.rs` exercising
`bevy-wesl-wetness` public APIs (clean-room, pure ASCII).

## Verified Invariants

1. **Film-Thickness, Contact-Angle & Roughness Bounds**:
   - Validates clamping and fail-closed errors across `[0, 2_000]` um film
     thickness and `[0, 1_800]` ddeg contact angles.
   - Verifies monotonically non-increasing `modulate_roughness_bps_pure` across
     `[0, 2_500, 5_000, 7_500, 10_000]` bps wetness and valid defaults for all
     3 `WetnessShaderKind` variants.
2. **Ten-Permutation WESL Validation & Uniform ABI Sizes**:
   - Confirms `256 / 160 / 128` byte uniform ABI constants and validates all 10
     compile-time permutations through `naga 30.0.2` (WGSL, SPIR-V, MSL) with
     10 distinct digests.
3. **Rain Rivulets, Puddles, Porous Cloth & Lightning LDR Clamp**:
   - Verifies clearcoat specular lift vs dry skin, anime face suppression,
     orthogonal gravity tangent projection, animated rivulets (`t=0.0` vs
     `t=0.5`), neckline drip handoff, Lagarde porous cloth darkening and
     saturation boost, animated Voronoi puddle ripples, HDR lightning core
     exceeding `1.0`, and hue-preserving WebGL2 LDR clamping (`<= 1.0`).
