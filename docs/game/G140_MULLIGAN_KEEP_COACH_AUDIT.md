# G140 Audit Report: `ef-mulligan-keep-coach`

## Scope

Audited all 8 source files under `crates/ef-mulligan-keep-coach/src/`:

- `lib.rs`
- `error.rs`
- `digest.rs`
- `showcase.rs`
- `types.rs`
- `opening_hand_keep_score_bounds.rs`
- `coach.rs`
- `commander_mulligan_odds.rs`

Baseline invariants verified: `#![forbid(unsafe_code)]` at crate root, 100% pure ASCII across all 8 source files, zero `unwrap()`/`expect()`/`panic!`/`unsafe` in production code, `ef_core::digest::fnv1a_64` reused via `digest.rs`, and all 4 zero-escape Kani proof harnesses intact (2 in `opening_hand_keep_score_bounds.rs`, 2 in `commander_mulligan_odds.rs`).

## Findings and Remediations

1. **HIGH -- O(N^2) CPU hang in `hypergeom_at_least_bps` and unbounded `pop_n` in `hypergeom_pmf` (`commander_mulligan_odds.rs`)**
   - Issue: `hypergeom_at_least_bps` invoked `hypergeom_pmf` up to `u16::MAX` times, each recomputing `ln_factorial` from scratch (billions of `ln()` calls on `pop_n = u16::MAX`). Direct `hypergeom_pmf` calls also lacked the documented `N <= 1000` upper guard.
   - Fix: Added `MAX_HYPERGEOM_POP = 1_000` guard to both `hypergeom_pmf` and `hypergeom_at_least_bps` (failing closed with `0.0` / `0`), precomputed the `ln_factorial` table once per `hypergeom_at_least_bps` call (`O(N)` instead of `O(N^2)`), and started summation at `min_hits.max(draws_n.saturating_sub(fail_avail))` to skip impossible terms.

2. **MEDIUM -- Combined `lands + ramp > lib_n` falsely yielded 0 bps commander-curve odds (`commander_mulligan_odds.rs`)**
   - Issue: `evaluate_commander_opening_hand` passed `rem_lands.saturating_add(rem_ramp)` unclamped into `hypergeom_at_least_bps`; when the sum exceeded `lib_n` (e.g., overlapping ramp/land counts or aggressive profile), `successes_k > pop_n` returned `0` bps instead of `10_000` bps.
   - Fix: Clamped `rem_mana = rem_lands.saturating_add(rem_ramp).min(lib_n)`.

3. **LOW -- Truncating `as u16` hand-count casts (`commander_mulligan_odds.rs`)**
   - Issue: `hand.len() as u16` and filtered counts in `evaluate_commander_opening_hand` could silently truncate if given a slice exceeding `u16::MAX` cards.
   - Fix: Replaced with `u16::try_from(...).unwrap_or(u16::MAX)`.

## Verification

Added regression suite `crates/ef-mulligan-keep-coach/tests/g140_mulligan_keep_coach_audit_tests.rs` (3 tests) and verified offline with `cargo fmt --check`, `cargo clippy --lib --tests --offline --locked -- -D warnings`, `cargo test --lib --tests --offline --locked`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`, and clean-room ASCII scans.
