# G140.353 GPU Holo Summon Render Audit

## Scope

Audited and hardened `crates/ef-gpu-holo-summon-render/src/` (6 Rust files + 1 WGSL shader):

- `error.rs`
- `gpu_ctx.rs`
- `holo_pass_budget_and_layer_bounds.rs`
- `lib.rs`
- `report.rs`
- `scene11_holo_summon.rs`
- `scene11_holo_summon.wgsl`

Branch: `feat/g140-gpu-holo-summon-render-audit` (base `f37c9998`). No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings and Fixes

1. **`crates/ef-gpu-holo-summon-render/src/gpu_ctx.rs`** (`map_read_buffer`)
   - Previously copied the mapped readback buffer via `view.to_vec()` before checking `data.len() != expected_bytes`.
   - Changed to validate `view.len() != expected_bytes` first, drop the view and call `buffer.unmap()`, and return `HoloSummonRenderError::ReadbackSizeMismatch` without allocating or copying a mismatched oversized buffer.

2. **`crates/ef-gpu-holo-summon-render/src/scene11_holo_summon.rs`** (`safe_normalize`, `inspect_scene11_hdr`, doc comment)
   - Guarded `safe_normalize` with `len2.is_finite() && len2 > 1.0e-12` so overflowing vector lengths (`len2 == inf`) return `fallback` instead of computing `v.scale(0.0)` (which can yield `NaN` on infinite components).
   - Widened HDR channels to `f64` before multiplying luminance weights in `inspect_scene11_hdr` (`f64::from(px[0]) * 0.2126 + f64::from(px[1]) * 0.7152 + f64::from(px[2]) * 0.0722`) to prevent `f32` overflow on extreme finite HDR values.
   - Replaced non-ASCII `U+00D7` (`256x256`) in the module doc comment with pure ASCII.

3. **`crates/ef-gpu-holo-summon-render/src/report.rs`** (doc comments)
   - Replaced two non-ASCII `U+00D7` (`256x256`) occurrences in doc comments with pure ASCII.

4. **Static Checks**
   - Verified `#![forbid(unsafe_code)]`, pure ASCII across all `src/*` files post-fix (including `scene11_holo_summon.wgsl`, kept unchanged to preserve shader digest stability), and intact zero-escape `#[cfg(kani)]` harnesses in `holo_pass_budget_and_layer_bounds.rs`.

## Regression Tests

Added `crates/ef-gpu-holo-summon-render/tests/g140_gpu_holo_summon_render_audit_tests.rs` (3 tests):

- `uniforms_reject_all_non_finite_float_parameters`: verifies all 12 float fields of `HoloSummonUniforms` reject `NaN`, `INFINITY`, and `NEG_INFINITY` with the matching `InvalidUniform` field name.
- `extreme_valid_uniform_clamps_stay_finite_on_cpu_reference`: verifies `f32::MAX`, negative, and out-of-range valid finite uniforms remain finite and clamped to `[0.0, 64.0]` on the CPU reference path.
- `showcase_and_dim_guards_fail_closed_on_invalid_dimensions`: verifies `validate_capture_dims` bounds, `workgroup_dispatch_2d` edge values, and pure-ASCII error reporting on `run_gpu_holo_summon_showcase_with_mode` with `0x32`.

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-gpu-holo-summon-render -- --check`: PASS
- `cargo clippy -j 2 -p ef-gpu-holo-summon-render --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 15.03s)
- `cargo test -j 2 -p ef-gpu-holo-summon-render --lib --test g140_gpu_holo_summon_render_audit_tests --test g140_gpu_holo_summon_render_qa_tests --test holo_pass_budget_and_layer_bounds_tests --offline --locked`: PASS (9/9; build 51.68s)
  - `src/lib.rs` unit tests: 0 passed; 0 failed; 0 ignored (0.00s)
  - `tests/g140_gpu_holo_summon_render_audit_tests.rs`: 3 passed; 0 failed; 0 ignored (0.00s)
  - `tests/g140_gpu_holo_summon_render_qa_tests.rs`: 3 passed; 0 failed; 0 ignored (0.01s)
  - `tests/holo_pass_budget_and_layer_bounds_tests.rs`: 3 passed; 0 failed; 0 ignored (0.00s)
- `python3 scripts/check_wall.py`: PASS (`3296 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`, `Direct External Deps=0`, `Merge Candidates=0`)
