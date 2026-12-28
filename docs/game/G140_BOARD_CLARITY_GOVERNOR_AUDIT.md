# G140 Audit: `ef-board-clarity-governor`

Scope: `crates/ef-board-clarity-governor/src/` (non-finite float guards, overflow/underflow checks, `#![forbid(unsafe_code)]`, intact zero-escape Kani harnesses, pure-ASCII hygiene).

## Findings and Fixes

- `crates/ef-board-clarity-governor/src/occlusion.rs`:
  - `intersection_fraction_of_zone`: checked finiteness of all `silhouette` and `zone` rectangle fields, `zone_area`, and the final ratio before clamping so `NaN`/`Inf` bounds return `0.0` instead of propagating `NaN` into `peak_zone_occlusion_fraction`.
- `crates/ef-board-clarity-governor/src/contrast.rs`:
  - `select_contrast_halo_for_backdrop`: sanitized non-finite and negative `halo_stroke_px` values to `0.0`.
  - Replaced `U+00D7` (`x`) doc-comment glyphs with pure ASCII.
- `crates/ef-board-clarity-governor/src/hitbox.rs`:
  - Replaced `U+00D7` (`x`) doc-comment glyphs with pure ASCII.
- `crates/ef-board-clarity-governor/src/token_stack_grouping_and_cap_bounds.rs`:
  - Replaced `.sum()` on `visible_sum` and `overflow_token_count` with `.fold(0_u64, u64::saturating_add)`.
- Verification notes:
  - All 9 `src/*.rs` files are pure ASCII with `#![forbid(unsafe_code)]` and intact zero-escape `#[cfg(kani)]` harnesses in `token_stack_grouping_and_cap_bounds.rs`.
- Regression tests added in `crates/ef-board-clarity-governor/tests/g140_board_clarity_governor_audit_tests.rs` (3 tests).
