# G140 Bevy WESL Hosiery Audit

## Scope

Audited all 4 source files under `crates/bevy-wesl-hosiery/src/`:

- `lib.rs`, `hosiery_material.rs`, `abyssal_material.rs`, `formal_proofs.rs`
- Checked parameter validation completeness, non-finite float propagation, `#![forbid(unsafe_code)]`, pure ASCII compliance, and Kani harness integrity.
- Embedded `.wesl` assets (`hosiery_skindentation.wesl`, `abyssal_void_parallax.wesl`) were not modified so shader digests remain unchanged.

## Findings and Fixes

1. **Missing color/HDR and `snag_u_center` validation** (`hosiery_material.rs`, `abyssal_material.rs`):
   - `HosieryOpticalProfile::validate` now validates `fabric_color`, `skin_color`, `iridescence_tint`, `sss_blood_tint` (`[0.0, 10.0]`), and `snag_u_center` (`[-10.0, 10.0]`).
   - `AbyssalVoidParams::validate` now validates `deep_indigo_hdr`, `violet_nebula_hdr`, and `cyan_star_hdr` (`[0.0, 100.0]`).
2. **Non-finite propagation in hosiery CPU evaluators** (`hosiery_material.rs`):
   - Guarded `smoothstep`, `evaluate_compression_bunching`, `evaluate_transmittance` (including `0.0 * inf -> 1.0` when `sigma == 0` or `thickness == 0`), `evaluate_skindentation_profile`, `evaluate_dual_lobe_sheen`, and `evaluate_wetness_albedo` (when `wet_cloth_enabled` is true) so `NaN`/`Inf` inputs never leak through `f32::clamp`.
3. **Non-finite propagation in abyssal CPU evaluators** (`abyssal_material.rs`):
   - Guarded `fract_f32`, `smoothstep`, `evaluate_parallax_uv_offset`, `evaluate_abyssal_layer_sample` (`effective_time`), and `evaluate_rift_border_glow` against `NaN`/`Inf` inputs and intermediate overflows.
4. **Defensive finiteness guards in formal reference helpers** (`formal_proofs.rs`):
   - Guarded `beer_lambert_optical_path` and `beer_lambert_optical_depth` against non-finite direct inputs while leaving all 5 zero-escape `#[kani::proof]` harnesses untouched.
5. **Verified clean**:
   - `#![forbid(unsafe_code)]`, 100% pure ASCII across all `src/*.rs`, zero `.unwrap()`/`.expect()`/`panic!`/`unsafe` outside the 3 plugin-init shader-asset assertions in `lib.rs`.

## Verification

Added `crates/bevy-wesl-hosiery/tests/g140_bevy_wesl_hosiery_audit_tests.rs` (3 tests) and ran offline inside `nix develop` with `CARGO_BUILD_JOBS=2` and `-j 2`:

- `cargo fmt -p bevy-wesl-hosiery -- --check`
- `cargo clippy -j 2 -p bevy-wesl-hosiery --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p bevy-wesl-hosiery --lib --test g140_bevy_wesl_hosiery_audit_tests --test g140_wesl_hosiery_qa_tests --test formal_property_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff and pure-ASCII scan
