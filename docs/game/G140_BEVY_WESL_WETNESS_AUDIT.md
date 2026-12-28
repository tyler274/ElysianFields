# G140.382 Audit: `bevy-wesl-wetness`

## Scope
- Crate: `crates/bevy-wesl-wetness/src/`
- Branch: `feat/g140-bevy-wesl-wetness-audit`
- Files updated:
  - `crates/bevy-wesl-wetness/src/cpu_ref.rs`
- Tests added:
  - `crates/bevy-wesl-wetness/tests/g140_bevy_wesl_wetness_audit_tests.rs`
- Unchanged invariants:
  - `#![forbid(unsafe_code)]` intact in `src/lib.rs` and `src/wetness_film_and_angle_bounds.rs`
  - Both zero-escape `#[cfg(kani)]` harnesses in `src/wetness_film_and_angle_bounds.rs` untouched
  - All embedded `.wesl` shader sources and digests untouched
  - Uniform ABI byte sizes unchanged (`256`, `160`, `128`)
  - Zero `Cargo.toml` / `Cargo.lock` / rules edits

## Findings & Fixes
1. **Non-finite UV/time/seed poisoning in CPU reference evaluators (`src/cpu_ref.rs`)**
   - `evaluate_rivulet_sample`, `evaluate_puddle_ripple`, and `evaluate_weather_fx_sample` previously passed raw `uv`, `time_secs`, and `seed` into `fract_f32` (`x - x.floor()`), `sin()`, and `smoothstep`, allowing `Inf`/`NaN` inputs to poison outputs to `NaN` or false full masks.
   - Added `sanitize_coord` (clamps finite values to `[-10_000.0, 10_000.0]`, maps non-finite to `0.0`), clamped `rivulet_speed`, `ripple_speed`, `wetness`, and `puddle_height_threshold`.
2. **Overflow in porous fabric luminance and weather FX emissive scaling (`src/cpu_ref.rs`)**
   - `non_neg_finite` mapped `+Inf` to `f32::MAX`, causing `luminance([f32::MAX; 3])` to overflow to `Inf` and yield `NaN` in `evaluate_porous_wet_fabric` (`wet_albedo`, `luminance_ratio`, `chroma_ratio`).
   - Added `sanitize_color` (`[0.0, 1.0e6]`) and applied it in `evaluate_porous_wet_fabric` and `evaluate_weather_fx_sample` (for `tint` and `emissive_intensity`).

## Verified Notes
- All 6 `src/*.rs` files are strictly pure ASCII.
- `src/plugin.rs` retains `.expect(...)` inside `Plugin::build` for embedded static WESL shader self-checks (`--features bevy-plugin` left off for RAM hygiene).
- All `validate()` methods in `src/uniforms.rs` enforce finiteness and range checks on every optical field.
