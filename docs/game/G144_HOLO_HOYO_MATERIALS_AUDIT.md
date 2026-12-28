# G144 Holo, Hoyo Import, and Materials Hardening Audit

Scope: standalone offline audit, surgical production hardening, and regression QA across:
- `crates/ef-gpu-holo-summon-render`
- `crates/ef-holo-summon-director`
- `crates/ef-hoyo-import`
- `crates/ef-hsr-character-materials`

## Production Fixes

1. `crates/ef-gpu-holo-summon-render/src/scene11_holo_summon.rs`
   - Replaced raw `(w as usize) * (h as usize)` in `render_scene11_cpu_reference` with `validate_capture_dims(w, h)?`.
   - Replaced raw `(pixel_count * 4) as u64` and `(pixel_count * 16) as u64` in `run_scene11_holo_summon` with `u64::try_from` + `checked_mul`, failing closed with `HoloSummonRenderError::InvalidDimensions`.

2. `crates/ef-holo-summon-director/src/director.rs` and `src/budget.rs`
   - Added `is_invisible_or_bidi_char` and `is_blank_or_invisible` helpers covering ASCII/Unicode control chars and invisible/bidi format characters (`U+00AD`, `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`).
   - Replaced `.trim().is_empty()` checks in `compile_holo_summon`, `validate_holo_summon`, and `BossPhase2Transition::validate` (`from_form_id`, `to_form_id`, `stinger_id`) so invisible-only or control-only identifiers fail closed.

3. `crates/ef-hoyo-import/src/lib.rs` and `src/mcp.rs`
   - Added `is_invisible_or_bidi_char` and `contains_forbidden_path_char` rejecting control and invisible/bidi format characters.
   - Enforced `contains_forbidden_path_char` in `resolve_target`, `export_bevy_blueprint` (`out_dir`), `groom_hair` (`out_obj`, `out_json`), and MCP `opt_mirror_root` / `req_nonempty_str`.
   - Escaped untrusted query and enum labels (`game`, `handedness`, `preset`) through `to_ascii_display` in error responses so control/bidi characters cannot spoof CLI or JSON-RPC output.

4. `crates/ef-hsr-character-materials/src/presets.rs`
   - Hardened `CharacterMaterialPreset::validate` to enforce finite physical bounds on `denier_range` (`0.0 <= min <= max`), `compression_bunching_stretch` (`> 0.0`), `garter_rigs` (`axial_t` in `0.0..=1.0`, `half_width_m > 0.0`, `clasp_tension_n >= 0.0`, `thigh_radius_m > 0.0`, `skin_compliance_m >= 0.0`, `bulge_ratio >= 0.0`, `taut_bridge_concave_gap_m >= 0.0`), and `contrast_layers` (`base_color_linear`, `metallic`, `roughness`, `sheen_weight` in `0.0..=1.0`).
   - Extracted shared `validate_contrast_layers` helper and wired `CalibrationVariantPreset::validate` to check `denier_target` (`finite && > 0.0`) and `contrast_layers`.

## Regression QA Suites Added

- `crates/ef-gpu-holo-summon-render/tests/g144_gpu_holo_render_audit_qa.rs` (3 tests)
- `crates/ef-holo-summon-director/tests/g144_holo_director_audit_qa.rs` (3 tests)
- `crates/ef-hoyo-import/tests/g144_hoyo_import_audit_qa.rs` (2 tests)
- `crates/ef-hsr-character-materials/tests/g144_hsr_materials_audit_qa.rs` (3 tests)

## Offline Verification

Executed inside `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ... -j 2 --offline --locked`:
- `cargo fmt -p ef-gpu-holo-summon-render -p ef-holo-summon-director -p ef-hoyo-import -p ef-hsr-character-materials -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-gpu-holo-summon-render -p ef-holo-summon-director -p ef-hoyo-import -p ef-hsr-character-materials --all-targets -- -D warnings`: PASS (0 warnings, 2.85s)
- `cargo test -j 2 --offline --locked -p ef-gpu-holo-summon-render -p ef-holo-summon-director -p ef-hoyo-import -p ef-hsr-character-materials --lib --tests`: PASS (`109/109`)
  - `ef-gpu-holo-summon-render`: `30/30` (`lib=0`, `g140_audit=3`, `g140_qa=3`, `g141_qa=3`, `g143_qa=3`, `g144_qa=3`, `gpu_holo_summon_render_tests=12`, `holo_pass_budget_and_layer_bounds_tests=3`)
  - `ef-holo-summon-director`: `35/35` (`lib=0`, `bevy_plugin=0`, `g140_audit=3`, `g140_qa=3`, `g141_qa=3`, `g144_qa=3`, `holo_summon_tests=21`, `summon_choreography_and_camera_bounds_tests=2`)
  - `ef-hoyo-import`: `21/21` (`lib=0`, `bin=0`, `g140_audit=3`, `g140_qa=3`, `g143_qa=2`, `g144_qa=2`, `groom_hair=4`, `hoyo_import_cli=4`, `pmx_mesh_and_bone_limit_bounds=3`)
  - `ef-hsr-character-materials`: `23/23` (`lib=0`, `g140_audit=3`, `g140_qa=3`, `g143_qa=3`, `g144_qa=3`, `hsr_materials_presets=8`, `reference_garment_pbr=3`)
- `python3 scripts/check_wall.py`: PASS (`4059 file(s) scanned, 0 violations`)
