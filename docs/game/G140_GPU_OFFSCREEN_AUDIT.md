# G140 Audit Report: `ef-gpu-offscreen`

## Scope
- Crate: `crates/ef-gpu-offscreen`
- Base commit: `6c2b285f`
- Files modified:
  - `crates/ef-gpu-offscreen/src/wesl_common.rs`
  - `crates/ef-gpu-offscreen/src/harness.rs`
  - `crates/ef-gpu-offscreen/src/shaders.rs`
  - `crates/ef-gpu-offscreen/src/scene6_hosiery.rs`
  - `crates/ef-gpu-offscreen/tests/g140_gpu_offscreen_audit_tests.rs`
  - `docs/game/G140_GPU_OFFSCREEN_AUDIT.md`
- Unchanged: `Cargo.toml`, `Cargo.lock`, rules corpus, `src/target_dim_and_readback_bounds.rs`.

## Findings & Fixes

### 1. Readback length/alignment validation and overflow guards (`src/wesl_common.rs`, `src/harness.rs`)
- **Severity**: High (panic / out-of-bounds readback)
- `padded_bytes_per_row` used unchecked `u32` multiply/add.
- `readback_unpadded_texture` sliced `raw[start..start + unpadded_row]` without validating `compute_readback_layout_pure` or checking `raw.len() >= required_bytes`, and did not unmap on error.
- `harness.rs::execute_scene_on_gpu` allocated and decoded mapped readback bytes without verifying `raw_bytes.len() as u64 == pixel_bytes`.
- `finalize_suite_report` summed `arena_live_bytes_after_free` with unchecked `+`.
- **Fix**: Reused `align_row_pitch_256_checked_pure` and `compute_readback_layout_pure` from `target_dim_and_readback_bounds.rs`; checked mapped slice lengths before allocating/slicing and unmapped cleanly on error; switched live-byte summation to `saturating_add`.

### 2. Short-slice OOB guard in Scene 6 optical compositor (`src/scene6_hosiery.rs`)
- **Severity**: Medium-High (panic)
- `composite_optical_frame` indexed `guides[i]`, `coop_hosiery[i]`, and `coop_foil[i]` without checking slice lengths against `pixel_count`, and used unchecked `(width as usize) * (height as usize)`.
- **Fix**: Used `checked_mul` and returned `OffscreenError::BufferMap` when any input slice is shorter than `pixel_count`.

### 3. Non-finite math and zero-dimension guards (`src/wesl_common.rs`, `src/shaders.rs`)
- **Severity**: Medium (NaN / Inf / div-by-zero)
- `normalize3` let `NaN`/`+INFINITY` bypass `len_sq <= 1.0e-12`.
- `mat4_perspective_rh_zo` divided by zero on degenerate `aspect`, `fovy_rad`, or `z_near == z_far`.
- `evaluate_scene_pixel` divided by `0.0` when `width == 0 || height == 0`, `render_cpu_reference` did not reject zero dims before looping, and `clamp01` preserved `NaN`.
- **Fix**: Added `!is_finite()` / degenerate checks to `normalize3`, `mat4_perspective_rh_zo`, and `clamp01`; returned `[0, 0, 0, 0]` / error on zero dimensions in `evaluate_scene_pixel` and `render_cpu_reference`.

### 4. Non-ASCII doc comments (`src/harness.rs`, `src/shaders.rs`, `src/scene6_hosiery.rs`)
- **Severity**: Clean-room hygiene
- Replaced all 12 non-ASCII doc-comment glyphs (`Delta`, `-`, `x`, `->`) so all 17 `src/*.rs` files are strictly pure ASCII.

## Invariants & Non-Findings
- `#![forbid(unsafe_code)]` enforced at crate root `src/lib.rs` and new audit test file.
- `src/target_dim_and_readback_bounds.rs`: pure-integer, checked 256-byte row alignment and 64 MiB readback cap, 2 intact zero-escape `#[cfg(kani)]` harnesses (`OFFSCREEN_BOUNDS_KANI_HARNESS_COUNT = 2`).
- Deferred note: `src/scene13_wetness.rs` retains 2 internal preset `.expect()` calls on infallible enum variants.
- Zero machine-local absolute paths, zero `DAB-` tokens in `crates/`, zero literal gated v4.x tokens.

## Verification
Run offline inside `nix develop`:
- `cargo fmt -p ef-gpu-offscreen -- --check`
- `CARGO_BUILD_JOBS=2 cargo clippy -j 2 -p ef-gpu-offscreen --lib --tests --offline --locked -- -D warnings`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-gpu-offscreen --lib audit_tests --offline --locked`
- `CARGO_BUILD_JOBS=2 cargo test -j 2 -p ef-gpu-offscreen --test g140_gpu_offscreen_audit_tests --test target_dim_and_readback_bounds_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room ASCII and hygiene scan on all touched files.
