# Harness Trial and Budget Bounds

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean invariants for `crates/ef-harness/src/harness_trial_and_budget_bounds.rs`.

## Invariants

- **Trial count clamping**: `MIN_HARNESS_TRIALS` (`1`) through `MAX_HARNESS_TRIALS` (`10_000`), bounded against an effective per-run cap.
- **Exact pass/fail/skip conservation**: `step_trial_accounting_pure` enforces `passed + failed + skipped == executed <= total_trials` with fail-closed `TrialBudgetExhausted` rejection once full.
- **Timeout budget conservation**: clamped to `100..=3_600_000` ms (`MIN_TIMEOUT_BUDGET_MS..=MAX_TIMEOUT_BUDGET_MS`). `tick_timeout_budget_pure` preserves `new_elapsed_ms + remaining_ms == timeout_ms` and rejects further trials with `TimeoutBudgetExhausted` on expiry.
- **Crate constant reuse**: re-exports `DEFAULT_MAX_FAILURE_ATTEMPTS` as `DEFAULT_TRIAL_RETRY_CAP`.

## Proof Harnesses

- `kani_trial_count_clamp_and_exact_conservation` (unconditional, zero assumption escapes)
- `kani_timeout_budget_clamp_and_monotonic_conservation` (unconditional, zero assumption escapes)

## Verification

- `cargo fmt -p ef-harness -- --check`
- `cargo clippy -j 2 -p ef-harness --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-harness --offline --locked`
- `cargo test -j 2 -p ef-harness --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
