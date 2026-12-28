# G140 GPU Cloth and Hair Compute Audit

## Scope

Audited `crates/ef-gpu-cloth-hair-compute/src/` covering:

- 120 Hz XPBD cloth (`scene7_cloth.rs`) and LSS hair strand (`scene8_hair.rs`) compute pipelines
- WebGPU dispatch clamping, strand/segment caps, and overflow-safe buffer sizing (`workgroup_dispatch_and_strand_bounds.rs`)
- Report aggregation (`report.rs`), adapter/staging context (`gpu_ctx.rs`), error surface (`error.rs`), and crate exports (`lib.rs`)
- Pure-ASCII compliance and non-finite input/metric hardening

## Findings and Fixes

1. **Non-ASCII multiplication glyphs in doc comments** (`scene7_cloth.rs`, `scene8_hair.rs`):
   - Replaced `U+00D7` (`x`) in module and function doc comments so all `src/*.rs` files are pure ASCII.
2. **Checked overflow vs cap ordering** (`workgroup_dispatch_and_strand_bounds.rs`):
   - In `canonical_scene_dispatch_budget`, validated `checked_cloth_buffer_bytes` before `cloth_grid_w.checked_mul(cloth_grid_h)` (replacing `saturating_mul`) so oversized grids return `BufferSizeExceedsCap` instead of silently saturating and overflowing grids return `BufferSizeOverflow`.
3. **Unchecked summary aggregation** (`report.rs`):
   - Switched `total_non_finite_count` and `total_leaked_bytes` to `saturating_add`.
4. **Short-slice panic guards and non-finite hardening** (`scene7_cloth.rs`, `scene8_hair.rs`):
   - Guarded `cpu_step_phase`, `execute_cloth_cpu_reference`, `vertices_to_diagnostic_frame`, and `evaluate_cloth_result` against short/mismatched slices and grid multiplication overflow.
   - Guarded `strands_to_gpu_nodes` against `n_nodes <= 1` division by zero, and guarded `cpu_step_hair_substep`, `execute_hair_cpu_reference`, `nodes_to_diagnostic_frame`, and `evaluate_hair_result` against short/mismatched slices and `n_nodes < 2`.
   - Sanitized `uniforms.gravity`, `uniforms.wind` (cloth) and `u.gravity`, `u.wind`, `u.collision_margin` (hair).
   - Guarded diagnostic pixel encoding `enc(x, lo, hi)` against non-finite values and non-positive spans (`hi <= lo`).
   - Skipped non-finite vertex/node pairs during cloth edge-error and hair segment-error aggregation so poisoned entries increment `non_finite_count` without turning mean/max metrics into `NaN` (preserving valid JSON serialization).
   - Added `is_finite()` checks to `passed` conditions in both result evaluators and switched `non_finite_count` / edge / segment counters to `saturating_add`.
   - Routed live GPU dispatch calculations in `run_scene7_on_gpu` and `run_scene8_on_gpu` through `canonical_scene_dispatch_budget`, `checked_workgroup_dispatch_pure`, and `checked_hair_buffer_bytes`.

## Verification

Added `crates/ef-gpu-cloth-hair-compute/tests/g140_gpu_cloth_hair_compute_audit_tests.rs` covering:

- Exact `BufferSizeOverflow`, `BufferSizeExceedsCap`, `ZeroWorkgroupSize`, `DispatchExceedsWebGpuLimit`, `StrandCountExceedsCap`, and `SegmentsPerStrandExceedsCap` errors
- Short-slice no-panic guards in `execute_cloth_cpu_reference` and `execute_hair_cpu_reference`
- Non-finite (`NaN`/`Inf`/`-Inf`) vertex and hair-node sanitization without poisoning neighbors
- Finite metric, zero-leak, zero-drift, and JSON-serialization contracts for 1-frame CPU fallbacks

Verification gates executed offline in `nix develop` with `CARGO_BUILD_JOBS=2` and `-j 2`:

- `cargo fmt -p ef-gpu-cloth-hair-compute -- --check`
- `cargo clippy -j 2 -p ef-gpu-cloth-hair-compute --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-gpu-cloth-hair-compute --lib --test g140_gpu_cloth_hair_compute_audit_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff and pure-ASCII scan
