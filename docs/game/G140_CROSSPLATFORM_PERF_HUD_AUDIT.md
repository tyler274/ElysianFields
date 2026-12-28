# G140.413: `ef-crossplatform-perf-hud` Safety, Bounds & Clean-Room Audit

## Scope

Audited `crates/ef-crossplatform-perf-hud/src/` for hex parsing edge cases, integer overflow/underflow, empty-slice panics, ring-buffer/arena caps, `#![forbid(unsafe_code)]`, pure-ASCII hygiene, and zero-escape Kani proofs. No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings & Fixes

1. **`accessibility.rs` (`parse_hex_rgb`)**:
   - Replaced `!raw.is_ascii()` with `!raw.bytes().all(|b| b.is_ascii_hexdigit())` to reject signed-hex strings (such as `"#+1+2+3"`) accepted by `u8::from_str_radix`.
2. **`accessibility.rs` (`FocusRingState::focus_next`, `FocusRingState::focus_prev`)**:
   - Reduced `self.active_index % len` before stepping so a deserialized out-of-range `active_index` (including `usize::MAX`) never overflows or panics.
3. **`profiler.rs` (`nearest_rank_percentile`)**:
   - Added an early `if sorted_ascending.is_empty() { return 0; }` guard in place of `debug_assert!`-only validation so release builds cannot panic on empty slices.
4. **`negotiator.rs` (`AdaptiveQualityController::with_config`)**:
   - Clamped initial mobile `battery_percent` via `.min(100)` to match `set_battery_state`.

## Verified Clean

- `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`) and in core submodules.
- All 6 `src/*.rs` files are 100% pure ASCII with zero raw Unicode dashes.
- `FrameProfiler` inline ring buffer strictly clamps capacity to `1..=FRAME_WINDOW_LEN` (`120`) and maintains exact `u128` running sums with zero heap allocation on `push` / `percentiles`.
- `GpuArenaTelemetry` rejects underflowing frees, latches leaks on `zero_leak_assert`, and guards `budget_bytes == 0`.
- Both zero-escape `#[cfg(kani)]` harnesses in `vram_estimator_and_frametime_budget_bounds.rs` remain intact.

## Regression Tests

Added `crates/ef-crossplatform-perf-hud/tests/g140_crossplatform_perf_hud_audit_tests.rs` (4 tests):
- `parse_hex_rgb_rejects_signed_and_non_hex_ascii`
- `focus_ring_handles_out_of_range_active_index_without_overflow`
- `nearest_rank_percentile_empty_slice_returns_zero`
- `profiler_capacity_and_arena_underflow_guards`

## Verification Commands

- `rustfmt --edition 2024` on all touched `.rs` files
- `cargo fmt -p ef-crossplatform-perf-hud -- --check`
- `cargo clippy -j 2 -p ef-crossplatform-perf-hud --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-crossplatform-perf-hud --lib --test g140_crossplatform_perf_hud_audit_tests --test g140_crossplatform_perf_hud_qa_tests --test perf_hud_tests --test vram_estimator_and_frametime_budget_bounds_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
