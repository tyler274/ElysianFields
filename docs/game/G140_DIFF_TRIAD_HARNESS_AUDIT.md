# G140 Diff Triad Harness Audit (`ef-diff-triad-harness`)

## Scope

Audited all 6 source files under `crates/ef-diff-triad-harness/src/` on branch `feat/g140-diff-triad-harness-audit` (base `0b42250e`).

Modified files:
- `crates/ef-diff-triad-harness/src/triad_diff_mismatch_and_budget_bounds.rs`
- `crates/ef-diff-triad-harness/src/gameplay_domain.rs`
- `crates/ef-diff-triad-harness/src/render_domain.rs`
- `crates/ef-diff-triad-harness/src/gui_domain.rs`

Added files:
- `crates/ef-diff-triad-harness/tests/g140_diff_triad_harness_audit_tests.rs`
- `docs/game/G140_DIFF_TRIAD_HARNESS_AUDIT.md`

Unchanged:
- `Cargo.toml`, `Cargo.lock`, `assets/rules/`
- `crates/ef-diff-triad-harness/src/lib.rs` (`#![forbid(unsafe_code)]`, pure ASCII)
- `crates/ef-diff-triad-harness/src/report.rs` (pure ASCII, fail-closed quorum assembly)
- Both unconditional zero-escape `#[cfg(kani)]` harnesses in `triad_diff_mismatch_and_budget_bounds.rs` intact.

## Findings and Fixes

1. **Sub-bps mismatch bypass under strict zero tolerance (`triad_diff_mismatch_and_budget_bounds.rs`)**:
   - In `evaluate_triad_parity_pure`, when `max_mismatch_bps == 0` and `mismatched = 1` out of `compared = 100_000`, integer bps truncation produced `rate_bps == 0`, bypassing `rate_bps > threshold_bps` and returning `Ok(...)` from `evaluate_domain_checks_strict`.
   - Added `|| (threshold_bps == 0 && mismatched > 0)` so strict zero-tolerance checks fail closed on any non-zero mismatch while leaving `mismatch_rate_bps_pure` and its Kani proofs unchanged.
2. **Unbounded loop-guard allocation (`gameplay_domain.rs`)**:
   - Guarded `cfg.loop_guard_max_steps` with private `MAX_LOOP_GUARD_STEPS = 4_096` so zero or extreme values (e.g., `usize::MAX`) fail Check 5 closed without allocating `runaway_seq`.
3. **Non-finite metric swallowing and empty-scene guard (`render_domain.rs`)**:
   - Checked `is_finite()` on `report.metrics.{psnr_db, ssim, perceptual_edge_err}` and `cfg.injected_psnr_override_db` before calling `f32::min`/`f32::max` (which otherwise silently drops `NaN`), incrementing `nan_or_inf_count` and keeping serialized metrics finite while failing closed.
   - Failed Check 1 closed if `suite.scene_reports` is empty.
4. **Saturating failure delta arithmetic (`gui_domain.rs`)**:
   - Switched Check 2 `delta` computation from raw subtraction/addition to `saturating_sub` / `saturating_add`.

## Verification

- `cargo fmt -p ef-diff-triad-harness -- --check`: PASS
- `cargo clippy -j 2 -p ef-diff-triad-harness --lib --tests --offline --locked -- -D warnings`: PASS (1m 19s)
- `cargo test -j 2 -p ef-diff-triad-harness --lib --tests --offline --locked`: PASS (`0` lib + `3` audit + `3` qa + `2` bounds + `22` regression = `30 passed; 0 failed`)
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3377 file(s) scanned, 0 violations.`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: `DRY Ratchet: PASS` (`merge_candidates=0`, `Direct External Deps=0`)
