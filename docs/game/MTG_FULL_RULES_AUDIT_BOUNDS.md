# `ef-mtg-full-rules-audit` Rule Coverage and Pass Bounds

Pure-integer, crate-root `#![forbid(unsafe_code)]`, `wasm32`-clean bounds module at
`crates/ef-mtg-full-rules-audit/src/audit_rule_coverage_and_pass_bounds.rs`.

## Reused Crate Definitions

- `crate::fixtures::MIN_REQUIRED_FIXTURES` as `MIN_REQUIRED_AUDIT_FIXTURES`
- `crate::fixtures::FixtureSuiteReport` for `validate_fixture_suite_coverage`

## Guarantees

1. **Exact Conservation and Zero-Total Fail-Closed**: `validate_rule_audit_counts`
   rejects `total == 0` with `ZeroTotalRules`, checked-add overflow with
   `CounterOverflow`, and `passed + failed + skipped != total` with
   `ConservationMismatch`.
2. **Overflow-Safe Basis-Point Coverage**: `coverage_bps`, `pass_rate_bps`, and
   `skip_rate_bps` compute `floor(numerator * 10_000 / total)` via `u128`, bounded to
   `0..=10_000` with `9_999 <= coverage_bps + skip_rate_bps <= 10_000`.
3. **Floor Enforcement**: `validate_coverage_and_pass_floors` and
   `validate_fixture_suite_coverage` enforce minimum fixture count, executed coverage,
   and pass-rate basis-point floors.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`RULES_AUDIT_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_rule_audit_conservation_and_zero_total_fail_closed`
- `kani_rule_audit_bps_coverage_bounds_and_partition`
