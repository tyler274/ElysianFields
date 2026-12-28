# G140 GPU Pathtrace Tabletop Audit (`ef-gpu-pathtrace-tabletop`)

Scope: Audit and harden `crates/ef-gpu-pathtrace-tabletop/src/` covering Scene 9
(tabletop card foil), Scene 10 (sheer/fishnet hosiery optics II), Scene 11
(DLSS 5 two-pass neural path tracing CPU references), bounds/NaN/overflow
guards, and pure-ASCII hygiene.

## Findings & Fixes

1. **`safe_normalize` and `l_dist` overflow to `NaN` on extreme finite vectors (`src/scene9_tabletop.rs`, `src/scene10_hosiery_ii.rs`)**
   - `f32::MAX` light vectors pass `validate()` (`is_finite() == true`) but overflow
     `v.dot(v)` to `f32::INFINITY`, making `v.scale(1.0 / len2.sqrt())` produce `NaN`.
   - Fix: Added `len2.is_finite()` to `safe_normalize` in both Scene 9 and Scene 10,
     sanitized `l_dist` and reused `safe_normalize` for `l_dir` in Scene 9, guarded
     `lattice_dist` against non-finite coords, and guarded `inspect_hosiery_hdr`
     against zero `width`/`height`.

2. **Scene 11 CPU reference overflow, OOB, and zero-dim panic guards (`src/scene11_dlss5_neural_pt.rs`)**
   - `run_scene11_pass1_cpu`: guarded normal normalization with `n_len_sq.is_finite()`,
     clamped `tile_count` to `inputs.dvsm_tiles.len()`, and returned early on zero
     dimensions, `checked_mul` overflow, empty `dvsm_tiles`, or short `gbuffer`.
   - `run_scene11_pass2_cpu`: rejected non-finite motion vectors (previously
     `px - f32::NEG_INFINITY.round() as i32` triggered `px - i32::MIN` integer overflow),
     switched to `saturating_sub`, and added zero-dimension/short-slice guards.
   - `compare_vec4_buffers`: widened channel delta to `f64` and guarded `psnr` with
     `is_finite()`.

3. **Pure-ASCII doc-comment cleanup (`src/report.rs`, `src/scene9_tabletop.rs`, `src/scene10_hosiery_ii.rs`)**
   - Replaced non-ASCII multiplication signs (`U+00D7`) and arrow (`U+2192`) in doc
     comments with ASCII `x` and `->`. All 8 `src/*.rs` files are now 100% pure ASCII.

## Verified Clean

- `#![forbid(unsafe_code)]`, zero `.unwrap()`/`.expect()`/`panic!` in `src/`.
- Pure-integer ReSTIR M-cap, ray-bounce, and VRAM tile-buffer bounds plus zero-escape
  Kani harnesses in `restir_reservoir_and_bounce_bounds.rs` remain intact.

## Verification

- Added `crates/ef-gpu-pathtrace-tabletop/tests/g140_gpu_pathtrace_tabletop_audit_tests.rs` (3 tests).
- Verified offline locked gates: `cargo fmt --check`, `cargo clippy --lib --tests -D warnings`,
  focused `cargo test`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet`,
  and clean-room diff scan.
