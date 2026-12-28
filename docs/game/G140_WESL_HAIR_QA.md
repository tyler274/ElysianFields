# G140 WESL Hair Strand Shading & Bounds QA

Integration QA summary for `crates/bevy-wesl-hair/tests/g140_wesl_hair_qa_tests.rs`.

Scope note: `bevy-wesl-hair` houses the WESL strand shading permutations, presets, CPU reference evaluators, and pure-integer strand/roughness/cuticle bounds (the 120 Hz Cosserat/XPBD solver lives in sibling physics crates).

## Verified Scenarios

1. **Presets & Marschner/Kajiya-Kay CPU parity** (`wesl_hair_presets_and_marschner_lobes_stay_finite_and_physical`):
   - All `HairPreset::ALL` optical configs pass validation and match `HAIR_UNIFORM_BYTES`.
   - `evaluate_marschner_lobes` returns finite non-negative `(R, TT, TRT)` lobes and `evaluate_angel_ring` stays finite and non-negative.
   - `apply_hair_tone_clamp` keeps LDR peak `<= 1.0` while preserving raw HDR when disabled.
2. **Deterministic WESL permutation validation** (`wesl_strand_permutations_compile_deterministically`):
   - All `8` compile-time permutations validate through `naga 30.0.2`.
   - Repeat compilation of `AngelRingFull` and `Webgl2StrandLdr` produces identical WGSL output and report digests.
3. **Pure-integer strand, roughness & cuticle bounds** (`hair_strand_roughness_and_cuticle_shift_bounds_hold`):
   - `allocate_hair_strands_bounded_pure` conserves `admitted + culled == requested` and `prior_active + admitted == new_active <= max_strands` across extreme inputs.
   - `clamp_hair_params_pure` is idempotent, `shifted_lobe_angle_decideg` saturates cleanly inside `[-100, 100]`, and `validate_hair_params` fails closed on out-of-range parameters.
