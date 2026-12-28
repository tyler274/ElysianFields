# G140 Audit Report: `ef-render-viewport-plan`

## Scope

- Crate: `crates/ef-render-viewport-plan`
- Branch: `feat/g140-render-viewport-plan-audit` (off `8f6889f2`)
- Source files audited in full (2,245 lines):
  - `src/bevy_plugin.rs` (290 lines)
  - `src/frame_graph.rs` (885 lines)
  - `src/hosiery_pass.rs` (602 lines)
  - `src/lib.rs` (215 lines) - `#![forbid(unsafe_code)]`
  - `src/resolution_scale_and_pass_budget_bounds.rs` (253 lines) - 2 zero-escape `#[kani::proof]` harnesses untouched

## Findings and Fixes

1. **`u32` multiplication overflow / wrap on large `hero_3d_count` (`src/frame_graph.rs`)**
   - `build_desktop_rt_passes`, `build_mobile_hybrid_passes`, and `build_webgpu_pbr_passes` computed VRAM using `hero_3d_count as u32 * <const>`, which panics in debug or wraps to tiny VRAM in release for large `hero_3d_count` (e.g., `300_000_000`).
   - Switched to `u32::try_from(hero_3d_count).unwrap_or(u32::MAX)` and `saturating_mul`.
   - Added `total_estimated_ms.is_finite()` to `frame_budget_ok`.

2. **Duplicate dependency edges in `validate_pass_dag` (`src/frame_graph.rs`)**
   - Deduplicated per-node `depends_on` edges via a local `BTreeSet<&str>` before pushing into `dependents` and incrementing `indegree` (using `saturating_add(1)`), avoiding inflated edge lists on repeated dependencies.

3. **Non-finite `f32` sanitization gaps in `adapt_hosiery_spec_for_target` (`src/hosiery_pass.rs`)**
   - `denier`, `energy_conserving_fresnel`, and `max_screen_coverage_px` checked `.is_finite()`, but `anisotropic_ratio`, `moire_filter_strength`, and `skin_transmission_tint` did not; `f32::NAN.clamp(0.0, 1.0)` preserves `NaN`.
   - Added explicit `.is_finite()` guards for all three fields so `adapt_hosiery_spec_for_target` always emits a finite, valid spec across all three platform targets.

4. **Pure-ASCII source hygiene (`src/{lib,bevy_plugin,frame_graph,hosiery_pass}.rs`)**
   - Replaced all literal `U+00E9` accented `moire` occurrences in doc comments, error display text, and test expectation messages with pure ASCII `moire`.

## Non-Blocking Observations

- `src/resolution_scale_and_pass_budget_bounds.rs` already uses pure `u128` overflow-safe integer math and preserves both zero-escape Kani harnesses untouched.
- `src/bevy_plugin.rs` is feature-gated behind `bevy-plugin`; its doc comments were cleaned to pure ASCII without altering plugin behavior.

## Regression Tests

- Added `crates/ef-render-viewport-plan/tests/g140_render_viewport_plan_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering:
  - Extreme `hero_3d_count = 300_000_000` saturating VRAM without panic/wrap across all 3 targets.
  - Poisoned `NaN`/`Inf`/`> 1.0` `HosieryPassSpec` sanitized cleanly by `adapt_hosiery_spec_for_target` and passing `validate_hosiery_spec`.
  - Duplicate valid dependency edges deduplicated cleanly in `validate_pass_dag`.

## Verification

- `cargo fmt -p ef-render-viewport-plan -- --check`: PASS
- `cargo clippy -j 2 -p ef-render-viewport-plan --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 7.78s)
- `cargo test -j 2 -p ef-render-viewport-plan --lib --tests --offline --locked`: PASS (27/27: 18 lib, 0 bevy_plugin_tests, 3 audit, 4 qa, 2 resolution_scale_and_pass_budget_bounds_tests)
- `python3 scripts/check_wall.py`: PASS (3452 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`)
- Clean-room scan (`src/*.rs` + owned files): PASS (`CLEAN_ROOM_DIFF_OK files=6 src_checked=5 escapes=0`)
