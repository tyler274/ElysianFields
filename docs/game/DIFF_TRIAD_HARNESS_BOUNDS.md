# Diff Triad Harness: Mismatch & Budget Bounds

Pure-integer triad engine parity accounting, basis-point mismatch rates, and
fail-closed zero-budget guards in
`crates/ef-diff-triad-harness/src/triad_diff_mismatch_and_budget_bounds.rs`.

## Components

- **Parity accounting & zero-budget guard (`check_triad_parity_accounting_pure`, `evaluate_triad_parity_pure`, `evaluate_domain_checks_strict`)**:
  Reuses `TriadDomainKind`. Enforces `1 <= budget <= MAX_TRIAD_COMPARISON_BUDGET`
  (`1_000_000`), `compared <= budget`, and overflow-checked
  `matched + mismatched == compared`, failing closed on any violation.
- **Mismatch rate basis points (`mismatch_rate_bps_pure`, `clamp_mismatch_threshold_bps_pure`)**:
  Uses overflow-safe `u128` arithmetic bounded strictly inside `0..=10_000` bps
  with a safe zero-compared floor (`0`).

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_triad_parity_accounting_and_zero_budget_fail_closed`
- `proof_mismatch_rate_bps_bounded_and_exact`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-diff-triad-harness -- --check`
- `cargo clippy -p ef-diff-triad-harness --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-diff-triad-harness --offline --locked -j 2`
- `cargo test -p ef-diff-triad-harness --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
