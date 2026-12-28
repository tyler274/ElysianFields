# G140 WESL Hosiery Sheer, Fishnet, and Garter Shader Parity QA

Integration QA suite added at
`crates/bevy-wesl-hosiery/tests/g140_wesl_hosiery_qa_tests.rs` exercising
`bevy-wesl-hosiery` public APIs under default features and `wasm32`.

## Verified Invariants

1. **Hosiery Presets, Beer-Lambert Transmission, Wetness & Skindentation**:
   - Validates all 8 presets (`sheer_5d`, `sheer_15d`, `semi_opaque_40d`,
     `matte_80d`, `diamond_fishnet`, `hex_fishnet`, `sheer_tulle_sleeve`,
     `scalloped_lace`), unit-interval transmittance/opacity complement closure,
     monotonic denier darkening (`5D > 40D > 80D`), wet-cloth darkening within
     `[0.0, 1.0]`, and `HosieryPatternKind` discriminants.
   - Confirms `SkindentationParams::validate` fails closed on non-finite and
     out-of-range inputs and that `evaluate_skindentation_profile` depresses
     under the strap center, bulges beside the edge, returns `0.0` outside
     support, and clamps `contact_ao` to `[0.15, 1.0]`.
2. **Uniform ABI Layouts & Abyssal Param Validation**:
   - Checks exact 16-byte-aligned sizes (`HosieryUniforms == 224` bytes,
     `AbyssalVoidUniforms == 144` bytes) and fail-closed `AbyssalVoidParams`
     validation.
3. **`naga 30.0.2` Multi-Backend Compilation Parity**:
   - Verifies all 12 `@if(...)` permutations (8 hosiery + 4 abyssal) validate
     across WGSL, SPIR-V, and MSL with deterministic pure-ASCII WGSL output.
