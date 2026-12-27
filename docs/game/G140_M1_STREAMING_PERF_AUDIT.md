# G140 Deep Audit: `m1-streaming-perf`

Ticket: `DAB-2882` (`[G140.544]`)
Branch: `feat/g140-m1-streaming-perf-audit` (off `2750c045`)
Crate: `crates/m1-streaming-perf`

## Scope

Full security, bounds, overflow/underflow, determinism, `#![forbid(unsafe_code)]`, pure-ASCII, and clean-room audit of all 10 source files in `crates/m1-streaming-perf/src/`:

- `lib.rs`, `domain.rs`, `engine.rs`, `virtualization.rs`, `redraw.rs`, `plugin.rs`, `workload.rs`, `benchmark.rs`, `streaming_budget_and_eviction_bounds.rs`, `bin/m1_streaming_perf_bench.rs`.

No edits were made to `Cargo.toml`, `Cargo.lock`, rules assets, or any other crate. Zero external dependencies were added. Both zero-escape `#[cfg(kani)]` harnesses in `src/streaming_budget_and_eviction_bounds.rs` remain intact.

## Findings and Targeted Fixes

1. **Non-finite geometry and overflow guards in `VirtualizedWindow` (HIGH)** - `src/virtualization.rs`
   - Public fields on `VirtualizedWindow` allowed callers (or restored snapshots) to pass `NaN`, `Infinity`, or non-positive geometry into `max_materialized_rows`, `visible_range`, `max_scroll_offset_px`, and `scroll_by`.
   - Added `is_finite() && > 0.0` guards to `max_materialized_rows`, `visible_range`, and `max_scroll_offset_px` (returning `0` / `0..0` / `0.0` on invalid geometry).
   - Clamped non-finite `total_rows as f32 * row_height_px` to `f32::MAX` (and checked `diff.is_finite()`), preventing `Inf - Inf = NaN` in `max_scroll_offset_px`.
   - Sanitized non-finite `scroll_offset_px` to `0.0` inside `visible_range` and `scroll_by`, and handled `base + delta_px` overflow to `+Inf`/`-Inf` cleanly.
2. **Unvalidated viewport geometry in `restore_snapshot` and overflow-safe turn count (HIGH)** - `src/engine.rs`
   - `StreamingPrototypeStore::restore_snapshot` previously installed `snapshot.transcript_window` and `ActiveCitation::VirtualizedLabTable::window` without validating positive finite geometry.
   - Re-validated both windows through `VirtualizedWindow::new(...)`, rejecting invalid dimensions with `StreamingPerfError::InvalidViewportGeometry` and sanitizing non-finite `scroll_offset_px` to `0.0`.
   - Replaced `workload.turns.len() as u32` with `u32::try_from(workload.turns.len()).unwrap_or(u32::MAX)`.
3. **Saturating arithmetic in formatting, sizing, and slot indexing (MEDIUM)** - `src/domain.rs`, `src/plugin.rs`, `src/benchmark.rs`
   - Replaced unchecked `+ 1` and `.sum()` calls in `ClinicalLabRow::write_row_text`, `MarkdownBlock::write_preview_into`, `MarkdownBlock::estimated_height_px`, `MarkdownBlock::char_count`, and `InlineSpan::char_len` with `saturating_add`.
   - Replaced unchecked `start + slot_idx` in `plugin.rs` with `saturating_add`.
   - Replaced `config.active_frames / 10 + 1` in `benchmark.rs` with `saturating_add(1)`.
4. **Pure-ASCII cleanup (LOW)** - `src/benchmark.rs`
   - Replaced 5 non-ASCII `U+00B1` (`plus-minus`) glyphs in comments with ASCII `+-` (matching `src/bin/m1_streaming_perf_bench.rs`), making all 10 source files 100% pure ASCII.

## Regression Tests Added

Added `crates/m1-streaming-perf/tests/g140_m1_streaming_perf_audit_tests.rs` (3 tests, `#![forbid(unsafe_code)]`):

- `virtualized_window_guards_non_finite_geometry_and_scroll_overflow`
- `restore_snapshot_rejects_invalid_transcript_and_citation_windows`
- `lab_row_write_row_text_handles_usize_max_and_i32_min_without_overflow`

## Verification

All offline gates passed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p m1-streaming-perf -- --check`: PASS
- `cargo clippy -j 2 -p m1-streaming-perf --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p m1-streaming-perf --lib --tests --offline --locked`: PASS (`13/13`: lib 0, bin 0, `feasibility` 5, `g140_m1_streaming_perf_audit_tests` 3, `g140_m1_streaming_perf_qa_tests` 3, `streaming_budget_and_eviction_bounds_tests` 2)
- `python3 scripts/check_wall.py`: PASS (`3488 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`DRY Ratchet: PASS`, `Merge Candidates (0)`, `Direct External Deps: 0`, `fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`)
- Clean-room & pure-ASCII scan: PASS (0 non-ASCII, 0 host paths, 0 proof assumption escapes, 0 ticket IDs in `crates/`, 0 gated v4.x tokens, 0 attribution markers).
