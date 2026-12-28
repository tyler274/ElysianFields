# G142 Solari 0.20, Dual-TLAS, PSR & Path-Trace Ray QA (`DAB-3014`)

Pure-offline QA audit and targeted fix for `crates/ef-solari-lighting` and
`crates/ef-render-pathtrace` (zero `Cargo.toml`, `Cargo.lock`, or rules edits).

## Real Bug Caught & Fixed

- **`crates/ef-solari-lighting/src/psr_materials.rs::route_hosiery_material`**:
  Previously forwarded `cos_theta_v` and `area_stretch` directly into
  `evaluate_hosiery_transmittance`, which sanitized `NaN`/`INFINITY` silently
  and returned `Ok(...)` instead of failing closed. Added explicit guards
  returning `Err(SolariError::NonFiniteOrOutOfRange("cos_theta_v"))` when
  `!cos_theta_v.is_finite() || !(0.0..=1.0).contains(&cos_theta_v)` and
  `Err(SolariError::NonFiniteOrOutOfRange("area_stretch"))` when
  `!area_stretch.is_finite() || area_stretch <= 0.0`, matching
  `route_metal_material`, `route_dielectric_material`,
  `route_holographic_card_foil`, and `specular_lobe_sampling_probability`.

## Test Coverage Added

- `crates/ef-solari-lighting/tests/g142_solari_tlas_psr_qa.rs`
  (`#![forbid(unsafe_code)]`, 3 tests):
  - `restir_defaults_reservoir_48b_and_spatial_radius_halving_hard_ban`: checks
    48-byte `UPSTREAM_UNIFIED_RESERVOIR_BYTES` / `SOLARI_DLSS5_RESERVOIR_BYTES`,
    64-byte `UPSTREAM_TLAS_INSTANCE_ENTRY_BYTES`, `OffWithDlssRr45` default vs
    opt-in `UnifiedOptIn` at `DEFAULT_MANY_LIGHT_THRESHOLD`, hard ban on
    `allow_spatial_radius_halving`, exposure/style-lock/semantic-class bounds,
    and `NativePbrFallback` routing on mobile/WebGPU/unsupported compute.
  - `dual_tlas_alignment_disjoint_slots_and_zero_leak_soak`: checks disjoint
    `TLAS_ALIGNMENT_BYTES`-aligned `current` and `previous` slots, zero-leak
    retirement, and 30-frame `audit_soak`.
  - `psr_metal_dielectric_foil_hosiery_and_specular_lobe_guards`: checks
    non-finite rejections across `specular_lobe_sampling_probability`,
    `route_holographic_card_foil`, and `route_hosiery_material`; validates all
    `HosieryPreset::ALL` guide buffers and canonical catalog count; and checks
    deterministic `run_solari_lighting_showcase().report_digest`.
- `crates/ef-render-pathtrace/tests/g142_pathtrace_hosiery_ray_qa.rs`
  (`#![forbid(unsafe_code)]`, 3 tests):
  - `compact_dual_tlas_reservoir_48b_abi_and_validation_guards`: compile-time
    assertion `!RESTIR_SPATIAL_RADIUS_HALVING_ALLOWED`, exact 48-byte
    `CompactDualTlasReservoir` ABI, and full rejection matrix.
  - `style_lock_blend_conservation_and_native_backend_fallback`: checks convex
    style-lock radiance blending across all 8 `SemanticMaterialGuideClass`
    entries and `NativeBevySolariNeural` fallback when external SDK is absent.
  - `hosiery_ray_bounce_conserves_energy_and_rejects_non_finite_inputs`: checks
    `transmittance + reflectance + absorbed == 1.0` across all
    `HosieryPreset::ALL` weaves and fail-closed rejection of non-finite stretch,
    `cos_theta`, UV, and optical parameters.

## Verified Offline Gates

- `cargo fmt -p ef-solari-lighting -p ef-render-pathtrace -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-solari-lighting -p ef-render-pathtrace --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-solari-lighting -p ef-render-pathtrace --lib --tests`: PASS (`67/67`)
  - `ef-render-pathtrace`: `22/22` (`lib` 0, `bevy_plugin_tests` 0, `g140_render_pathtrace_audit_tests` 3, `g140_render_pathtrace_qa_tests` 3, `g141_render_pathtrace_qa` 3, `g142_pathtrace_hosiery_ray_qa` 3, `neural_pt_style_lock_tests` 2, `pathtrace_core` 8)
  - `ef-solari-lighting`: `45/45` (`lib` 29, `dlss5_neural_policy_tests` 2, `g140_solari_lighting_audit_tests` 4, `g140_solari_lighting_qa_tests` 3, `g141_solari_lighting_qa` 4, `g142_solari_tlas_psr_qa` 3, `g97_solari_live_presets` 0)
- `python3 scripts/check_wall.py`: PASS (`3658 file(s) scanned, 0 violations` prior to adding this doc; re-verified before commit)
