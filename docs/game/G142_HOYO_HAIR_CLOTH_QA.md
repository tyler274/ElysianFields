# G142 HoYoverse Catalog, Hair XPBD & Hosiery/Cloth QA (`DAB-3004`)

Pure-offline QA verification for `crates/bevy-any-hair`,
`crates/ef-cloth-hair-sim`, and `crates/ef-hoyo-model-catalog` (test + doc
only; zero runtime, `Cargo.toml`, `Cargo.lock`, or rules edits).

## Test Coverage Added

- `crates/bevy-any-hair/tests/g142_any_hair_xpbd_qa.rs`
  (`#![forbid(unsafe_code)]`, 3 tests):
  - `strand_segment_and_particle_budget_caps_fail_closed_and_sanitize`: verifies
    `CosseratStrandBudgetConfig::validate()` rejects invalid tick rate, strand,
    master-guide, segment, and particle caps; confirms `sanitized()` clamps
    extreme inputs and `check_groom_allocation` caps particles within
    `MAX_PARTICLES_PER_GROOM`.
  - `compliance_damping_substeps_and_lod_monotonicity_clamps`: confirms
    `clamp_compliance_bps(x) + effective_stiffness_bps(x) == 10_000`, stretch
    ratio and substep timing bounds, deterministic `digest()` sensitivity, and
    monotonic LOD tier strand budgets.
  - `capsule_clearance_3d_projection_and_error_bounds`: verifies 3D capsule
    clearance projection pushes penetrating points outside `min_clearance_um`
    and rejects oversized radius or below-minimum clearance.
- `crates/ef-cloth-hair-sim/tests/g142_hosiery_skindentation_qa.rs`
  (`#![forbid(unsafe_code)]`, 2 tests):
  - `garter_seam_ipc_barrier_and_denier_monotonic_bounds`: checks clamped
    garter-strap strain, stretch, skindentation, and edge bulge maxima; IPC
    `d_hat_um`/`thickness_offset_um` validation, clearance states, and extreme
    `i64::MIN`/`i64::MAX` barrier energy; and monotonic `10..=120` denier
    opacity with grazing boost.
  - `cloth_solver_and_capsule_handle_non_finite_inputs_deterministically`:
    verifies non-finite capsule projection and triangle area stretch recovery,
    `NaN` damping / `INFINITY` margin sanitization in `ClothSolver`, pinned
    vertex invariance, deterministic multi-step parity, and fail-closed
    rejection of non-finite gravity.
- `crates/ef-hoyo-model-catalog/tests/g142_pmx_bounds_qa.rs`
  (`#![forbid(unsafe_code)]`, 3 tests):
  - `pmx_header_and_count_limits_reject_malformed_inputs`: rejects bad magic,
    oversized input (`InputTooLarge`), unsupported PMX version, and invalid
    text encoding ID.
  - `catalog_json_rejects_malformed_payload_and_normalizes_slugs`: rejects
    malformed JSON, checks `normalize_viewer_slug`, and parses valid
    `RawPhoshcoCharacter` entry.
  - `garter_rig_audit_digest_order_independent_and_commercial_gate`: verifies
    order-independent 16-hex FNV-1a audit digest, duplicate anchor/bone ID
    detection, out-of-range anchor/spring rejection, `Commercial` original-IP
    mesh failure, and strictly dissipative `step_damped_spring_energy_bps`.

## Findings

Zero blocking bugs found across all three crates.

## Verified Offline Gates

- `cargo fmt -p ef-hoyo-model-catalog -p bevy-any-hair -p ef-cloth-hair-sim -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-hoyo-model-catalog -p bevy-any-hair -p ef-cloth-hair-sim --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-hoyo-model-catalog -p bevy-any-hair -p ef-cloth-hair-sim --lib --tests`: PASS (`79/79`)
  - `bevy-any-hair`: `26/26` (`lib` 0, `any_hair_tests` 5, `formal_property_tests` 6, `g140_bevy_any_hair_audit_tests` 2, `g140_bevy_any_hair_qa_tests` 3, `g142_any_hair_xpbd_qa` 3, `strand_stability_and_budget_tests` 7)
  - `ef-cloth-hair-sim`: `25/25` (`lib` 0, `bevy_plugin_tests` 0, `g140_cloth_hair_sim_audit_tests` 2, `g140_cloth_hair_sim_qa_tests` 4, `g141_cloth_hair_sim_qa` 3, `g142_hosiery_skindentation_qa` 2, `hair_cloth_hosiery` 11, `hosiery_and_ipc_stability_bounds_tests` 3)
  - `ef-hoyo-model-catalog`: `28/28` (`lib` 0, `g140_hoyo_model_catalog_audit_tests` 2, `g140_hoyo_model_catalog_qa_tests` 3, `g141_hoyo_catalog_qa` 3, `g142_pmx_bounds_qa` 3, `g99_wuwa_catalog_tests` 4, `pmx_catalog_tests` 8, `pmx_commercial_and_rig_flags_tests` 2, `skindentation_and_garter_rig_audit_tests` 3)
- `python3 scripts/check_wall.py`: PASS (`3647 file(s) scanned, 0 violations` prior to adding this doc; re-verified before commit)
