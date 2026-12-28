# G140 HSR Character Materials Audit

Scope: `crates/ef-hsr-character-materials/src/`

## Findings and Hardening Changes

1. **Extended finite/range preset validation (`lib.rs`, `presets.rs`)**:
   - Added `HsrMaterialError::InvalidPresetParam { preset, reason }`.
   - Extended `CharacterMaterialPreset::validate()` to reject non-finite values in `garter_rigs`, non-finite/non-positive mass or negative stiffness/damping in `jiggle_presets`, and non-finite fields in `contrast_layers`.

2. **Non-finite guards and node cap in rig builders (`binding.rs`)**:
   - Guarded `build_garter_strap_rig` against empty `control_points` and non-finite `axial_t`, `diagonal_pitch_amplitude`, and `taut_bridge_concave_gap_m` (previously `NaN.clamp(...)` returned `NaN` and `INFINITY * 0.0` produced `NaN`).
   - Added `MAX_JIGGLE_NODE_COUNT` (`64`) and sanitized `root_position`, `step_offset`, `node_mass_kg`, and linear/angular stiffness and damping inside `build_jiggle_chain`.

## Verified Clean

- Zero non-ASCII bytes across all files in `crates/ef-hsr-character-materials/src/`.
- `#![forbid(unsafe_code)]`, zero `.unwrap()`/`.expect()`/`panic!` in production paths.
- `evaluate_denier_opacity_bps` normalizes `DenierFalloffProfile` prior to subtraction, preventing underflow.
- Zero-escape Kani harnesses intact in `reference_garment_pbr.rs`.

## Regression Tests

- `crates/ef-hsr-character-materials/tests/g140_hsr_character_materials_audit_tests.rs`:
  - `all_benchmark_presets_pass_extended_finite_validation`
  - `preset_validation_rejects_non_finite_garter_jiggle_and_contrast_fields`
  - `build_garter_and_jiggle_sanitize_non_finite_inputs_and_cap_nodes`
