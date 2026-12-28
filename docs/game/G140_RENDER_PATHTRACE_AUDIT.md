# G140 Audit: `ef-render-pathtrace`

## Scope

Audited all 8 source files under `crates/ef-render-pathtrace/src/` (2,571 lines) on branch
`feat/g140-render-pathtrace-audit` (off `8f6889f2`):

- `lib.rs` (77 lines)
- `budgets.rs` (253 lines)
- `bvh.rs` (584 lines)
- `neural_pt_style_lock.rs` (344 lines; both zero-escape `#[cfg(kani)]` harnesses untouched)
- `restir.rs` (374 lines)
- `tiers.rs` (263 lines)
- `upscaler.rs` (318 lines)
- `bevy_plugin.rs` (358 lines; optional `bevy-plugin` feature)

No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings and Fixes

1. **Corrupted deserialized BVH panics/cycles and stretch product overflow (`src/bvh.rs`)**
   - Hardened `BvhTree::intersect_ray` with `.get(node_idx)` lookup, `start.checked_add(count)` + `self.triangles.get(start..end)` bounds checks, and a deterministic `max_visits = self.nodes.len().saturating_mul(2).max(1)` traversal cap so tampered deserialized BVHs cannot panic, loop infinitely, or grow the stack unboundedly.
   - Guarded `stretch_u * stretch_v` in `evaluate_hosiery_ray_bounce` with `.is_finite()`, returning `PathTraceError::InvalidInput` on overflow.
2. **Non-finite sum overflow in frame budget audit (`src/budgets.rs`)**
   - Added an explicit `!observed.is_finite()` branch in `audit_frame_budget` so pass-timing sums overflowing `f32::MAX` report a clean non-finite overflow violation rather than `"frame time inf ms exceeds ..."`.
3. **Reservoir weight-sum overflow and NRC firefly clamp on `f32::MAX` (`src/restir.rs`)**
   - Guarded `weight_sum` accumulation in `update_reservoir` and `merge_reservoirs` with `next_sum.is_finite()` so overflowing huge samples do not poison the reservoir with `Inf`/`NaN`.
   - Hardened `clamp_firefly` when weighted luminance overflows to `Inf` by normalizing via the finite maximum channel instead of zeroing to black.
4. **Upscaler combined-luminance overflow (`src/upscaler.rs`)**
   - Clamped non-finite `diffuse_reconstructed + specular_reconstructed` to `f32::MAX` in `reconstruct_deterministic`.
5. **Pure-ASCII doc-comment cleanup (`src/{budgets,bvh,upscaler}.rs`)**
   - Replaced `U+2013` en-dashes with `-`, `U+00F6` with `o`, and `U+00E0` with `a` so all 8 `src/*.rs` files are strictly pure ASCII.
   - Verified crate-root `#![forbid(unsafe_code)]`, zero production `.unwrap()`/`.expect()`/`panic!`, and both `#[cfg(kani)]` harnesses untouched.

## Regression Tests Added

- `crates/ef-render-pathtrace/tests/g140_render_pathtrace_audit_tests.rs` (3 tests, `#![forbid(unsafe_code)]`):
  - `bvh_traversal_handles_corrupted_deserialized_indices_and_cycles`
  - `hosiery_and_budget_audit_reject_f32_product_and_sum_overflow`
  - `restir_nrc_and_upscaler_remain_finite_under_f32_max`

## Offline Verification

- `cargo fmt -p ef-render-pathtrace -- --check`: PASS
- `cargo clippy -j 2 -p ef-render-pathtrace --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 2.37s)
- `cargo test -j 2 -p ef-render-pathtrace --lib --tests --offline --locked`: PASS (16/16: lib 0, `bevy_plugin_tests` 0, `g140_render_pathtrace_audit_tests` 3, `g140_render_pathtrace_qa_tests` 3, `neural_pt_style_lock_tests` 2, `pathtrace_core` 8)
- `python3 scripts/check_wall.py`: PASS (3452 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`Merge candidates: 0`, `Direct External Deps: 0`, `fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`)
- Clean-room scan: `CLEAN_ROOM_OK: 9 files pure ASCII, zero forbidden tokens`.
