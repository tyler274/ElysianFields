# G140.379 Audit: `bevy-wesl-gemstone`

- Scope: `crates/bevy-wesl-gemstone/src/` (branch `feat/g140-bevy-wesl-gemstone-audit` off `8f729117`)
- Dependencies / shaders / rules: zero `Cargo.toml` / `Cargo.lock` / rules edits; `shaders/gemstone_spectral_rt.wesl` untouched; zero new duplicate hash helpers.

## Findings and Fixes

1. **Uniform buffer validation gaps (`crates/bevy-wesl-gemstone/src/uniforms.rs`)**
   - Hardened `GemstonePlaneUniforms::validate` to check:
     - `max_bounces` in `1..=MAX_GEMSTONE_BOUNCES` (fails closed with `GemstoneParamError::OutOfRange`),
     - finiteness across all `view_proj` matrix elements and `camera_pos_exposure[..3]`,
     - non-zero finite normals and finite distances across `planes[..plane_count]`,
     - `ConcaveMandrelDescriptor::validated()` across `mandrel_axes`/`mandrel_origins[..mandrel_count]`.
2. **NaN/Inf optical reference guards (`crates/bevy-wesl-gemstone/src/cpu_ref.rs`)**
   - Added `clamp_finite` and `finite_nonneg` helpers so Rust's `f32::NAN.clamp(...) -> NaN` cannot poison optical math outputs.
   - Guarded `safe_normalize_or_up` against squared-length overflow (`!len_sq.is_finite()`).
   - Guarded `smoothstep`, `cauchy_ior`, `fresnel_exact_dielectric`, `fresnel_schlick_dielectric`, `effective_absorption_rgb`, `beer_lambert_transmittance` (preventing `inf * 0.0 == NaN`), `clamp_ldr_hue_preserving`, `intersect_capped_cylinder` (finite `radius`/`half_length`), and `sample_gem_environment` against `NaN`/`Inf` inputs.
3. **Verified clean invariants**
   - Crate-root `#![forbid(unsafe_code)]` present in `src/lib.rs`.
   - All 6 `src/*.rs` files are pure ASCII with zero restricted path/token leaks and zero runtime panics in math/validation paths (only 3 static shader compile `.expect()` calls inside `BevyGemstonePlugin::build` left untouched to avoid masking shader build errors).
   - Zero-escape `#[cfg(kani)]` harnesses in `src/gemstone_dispersion_and_bounce_bounds.rs` (2) remain intact.

## Tests Added

- `crates/bevy-wesl-gemstone/tests/g140_bevy_wesl_gemstone_audit_tests.rs` (2 tests):
  - `uniforms_validate_checks_bounces_camera_view_proj_planes_and_mandrels`
  - `cpu_ref_optical_helpers_stay_finite_on_nan_and_inf_inputs`

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:
- `cargo fmt -p bevy-wesl-gemstone -- --check`: PASS
- `cargo clippy -j 2 -p bevy-wesl-gemstone --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 47.76s)
- `cargo test -j 2 -p bevy-wesl-gemstone --lib --test g140_bevy_wesl_gemstone_audit_tests --test g140_wesl_gemstone_qa_tests --test gemstone_dispersion_and_bounce_bounds_tests --test gemstone_wesl_tests --offline --locked`: PASS (17/17: lib 0/0 [0.00s], `g140_bevy_wesl_gemstone_audit_tests` 2/2 [0.00s], `g140_wesl_gemstone_qa_tests` 3/3 [0.00s], `gemstone_dispersion_and_bounce_bounds_tests` 2/2 [0.00s], `gemstone_wesl_tests` 10/10 [0.19s]; build 5m 55s)
- `python3 scripts/check_wall.py`: PASS (`3322 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
