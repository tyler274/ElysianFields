# G141 HoYoverse Model Catalog & Scene Studio QA (`DAB-2965`)

Pure-offline QA verification for `crates/ef-hoyo-model-catalog` and
`crates/ef-scene-studio` (test + doc only; zero runtime or `Cargo.*` edits).

## Test Coverage Added

- `crates/ef-hoyo-model-catalog/tests/g141_hoyo_catalog_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `sha256_file_matches_sha256_bytes_across_empty_nist_and_multi_chunk_payloads`: verifies streaming `ef_core::digest::Sha256` inside `sha256_file` matches NIST empty (`e3b0c442...`) and `"abc"` (`ba7816bf...`) vectors, and matches `sha256_bytes` on a `140_000`-byte payload spanning 3 x 64 KiB read chunks (lowercase 64-hex).
  - `pmx_commercial_gate_blocks_third_party_archetypes_even_if_swapped_flag_set`: verifies `pmx_allows_selection` blocks third-party PMX under `Commercial` even when `clean_room_swapped == true`; verifies all 9 `CharacterRigArchetype::ALL` presets carry unique pure-ASCII `replacement_prompt_key` values, `non_commercial_only == true`, and distinct Commercial vs NonCommercial digests.
  - `garter_rig_audit_prompt_len_boundaries_and_spring_damping_saturation`: verifies empty anchor/spring arrays under `NonCommercial` (`min_observed_damping_bps == MAX_SPRING_DAMPING_BPS`), `Commercial` prompt length boundary (`MIN_COMMERCIAL_PROMPT_LEN - 1` fails vs `MIN_COMMERCIAL_PROMPT_LEN` passes), and `step_damped_spring_energy_bps` saturation at `0` / `MAX_SPRING_DAMPING_BPS` / `u32::MAX`.
- `crates/ef-scene-studio/tests/g141_scene_studio_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `scene_doc_self_parent_duplicate_node_and_quat_epsilon_bounds`: verifies self-parent cycle, duplicate node ID, empty node ID detection, `Transform3D::validate()` inside/outside `QUAT_NORM_EPSILON`, and `NaN` scale rejection.
  - `gizmo_rejects_non_finite_delta_and_clamps_scale_above_floor`: verifies `NodeNotFound`, `InvalidTransform` on `NaN`/`Inf`/`-Inf` deltas, and uniform shrink clamping to `>= MIN_GIZMO_SCALE`.
  - `hot_reload_reconciliation_revision_monotonicity_and_digest_determinism`: verifies sorted `affected_node_ids`, monotonic `revision` increments on add/modify/remove, zero bump on no-op, and deterministic `compute_scene_digest`.

## Real Non-Blocking DRY Note

- `crates/ef-scene-studio/src/scene_doc.rs` defines its own private `fnv1a_64` helper instead of sharing `ef_core::digest::fnv1a_64`.

## Verified Offline Gates

- `cargo fmt -p ef-hoyo-model-catalog -p ef-scene-studio -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-hoyo-model-catalog -p ef-scene-studio --all-targets -- -D warnings`: PASS (0 warnings, 3.70s)
- `cargo test -j 2 --offline --locked -p ef-hoyo-model-catalog -p ef-scene-studio --lib --tests`: PASS (`51/51`)
  - `ef-hoyo-model-catalog`: `25/25` (`lib` 0, `g140_hoyo_model_catalog_audit_tests` 2, `g140_hoyo_model_catalog_qa_tests` 3, `g141_hoyo_catalog_qa` 3, `g99_wuwa_catalog_tests` 4, `pmx_catalog_tests` 8, `pmx_commercial_and_rig_flags_tests` 2, `skindentation_and_garter_rig_audit_tests` 3)
  - `ef-scene-studio`: `26/26` (`lib` 0, `editor_workflow` 6, `g140_scene_studio_audit_tests` 2, `g140_scene_studio_qa_tests` 3, `g141_scene_studio_qa` 3, `scene_studio` 10, `studio_timeline_and_preset_bounds_tests` 2)
