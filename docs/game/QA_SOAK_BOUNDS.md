# QA Soak: Duration & Outcome Conservation Bounds

Pure-integer guards for QA soak tick clamping, exact pass/fail/crash outcome
conservation, and fail-closed zero-crash release gate validation in
`crates/ef-qa-soak/src/soak_duration_and_conservation_bounds.rs`.

## Components

- **Soak tick clamping (`clamp_soak_ticks_pure`, `validate_soak_ticks_pure`)**:
  Enforces `MIN_SOAK_TICKS..=MAX_SOAK_TICKS` (`1..=100_000`, default `1_000`).
- **Outcome conservation (`check_soak_outcome_conservation_pure`, `pass_rate_bps_pure`)**:
  Verifies overflow-checked `passed + failed + crashed == total_runs` and computes
  safe basis-point pass rates in `0..=10_000` with a zero floor.
- **Zero-crash release gate (`validate_soak_release_gate_pure`)**:
  Fails closed on zero runs, conservation mismatch, any crash (`crashed > 0`),
  or any failure (`failed > 0`).

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_soak_ticks_clamp_and_validate_exact`
- `proof_soak_outcome_conservation_and_zero_crash_gate`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-qa-soak -- --check`
- `cargo clippy -p ef-qa-soak --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-qa-soak --offline --locked -j 2`
- `cargo test -p ef-qa-soak --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
