# Arena GUI E2E Bounds

Pure-integer E2E scenario step-cap clamping, strict monotonic step progression,
and exact `passed + failed + skipped == total` assertion conservation for
`ef-arena-gui-e2e`.

## Invariants

- **Step cap clamping**: `clamp_e2e_step_cap_pure` clamps requested step
  ceilings into `[MIN_E2E_STEPS (1), MAX_E2E_STEPS (2_048)]` (default `128`).
- **Monotonic step progression**: `advance_e2e_step_pure` enforces
  `0 <= next < eff_cap` and `next > prev`.
- **Assertion conservation**: `E2eAssertionAccounting::record_checked`
  preserves `passed + failed + skipped == total` via `u128` verification,
  failing closed on unconserved starting states (`AssertionConservationMismatch`)
  or `u64::MAX` overflow (`CounterOverflow`).

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`E2E_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_e2e_step_cap_and_monotonic_progression`
- `kani_e2e_assertion_exact_conservation`
