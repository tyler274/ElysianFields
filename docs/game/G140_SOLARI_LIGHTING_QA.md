# `ef-solari-lighting` Reservoir ABI, DLSS-RR Default-Off, and PSR QA

Integration QA summary for `crates/ef-solari-lighting/tests/g140_solari_lighting_qa_tests.rs`.

## Verified Contracts

- **48-byte unified reservoir ABI stride**: verifies `UPSTREAM_UNIFIED_RESERVOIR_BYTES == 48` and `SOLARI_DLSS5_RESERVOIR_BYTES == 48` across both policy modules. (The concrete reservoir GPU struct lives outside this policy crate; `ef-solari-lighting` enforces its 48-byte ABI stride.)
- **ReSTIR-off-by-default with DLSS-RR v4.5**: desktop hardware RT keeps `SolariRestirPolicy::OffWithDlssRr45` (`unified_reservoir_bytes == 0`) below `DEFAULT_MANY_LIGHT_THRESHOLD`, switches to `UnifiedOptIn` (`48` bytes) at/above the threshold or without DLSS-RR, enforces `DEFAULT_PRIMARY_VERTEX_ROUGHNESS_MIN`, hard-bans `allow_spatial_radius_halving`, rejects mismatched reservoir strides, and keeps WebGPU free of ReSTIR and dual-TLAS.
- **Dielectric specular boost bounds**: confirms `specular_lobe_sampling_probability` floors smooth dielectrics at `DIELECTRIC_SPECULAR_FLOOR` (`0.5`), converges to energy proportionality at roughness `1.0`, stays finite in `[0.0, 1.0]` and `>= energy_prob` across the luminance/roughness grid, and rejects negative/NaN/out-of-range inputs.
- **Extended metal/dielectric/foil/hosiery PSR routing**: checks roughness cutoffs for `Metal` (`<= 0.35`, `PrimarySurfaceReplace`) and `Dielectric` (`<= 0.25`, `DualLobeSplitPsr`), `HolographicCardFoil` thin-film dual-lobe routing, any-hit requirements and `RefractiveContinue` for open fishnet/lace hosiery presets, `canonical_psr_catalog` coverage, and fail-closed `validate_guide_buffer` checks.
