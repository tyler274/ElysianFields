# Live Release Gate Bounds

Fail-closed release gate quorum verification, exact `pass + fail + skip`
conservation, and monotonic verdict downgrade (`Pass -> Hold -> Reject`) for
`ef-live-release-gate`.

## Invariants

- **Monotonic verdict downgrade**: `downgrade_pure` only worsens verdicts
  (`Pass -> Hold -> Reject`), is commutative and idempotent, and never upgrades
  a held or rejected release.
- **Fail-closed quorum**: `evaluate_quorum_pure` returns
  `(true, GateVerdict::Pass)` strictly when `required_total > 0`,
  `required_passed == required_total`, `required_failed == 0`,
  `required_skipped == 0`, and `proof_escapes <= DEFAULT_MAX_PROOF_ESCAPES`.
  Zero mandatory gates or skipped mandatory gates hold; failures, unconserved
  counts, or proof escapes reject.
- **Exact accounting**: `ReleaseGateAccounting::step_checked` conserves both
  overall `pass + fail + skip` and mandatory `required_passed + required_failed
  + required_skipped == required_total`, failing closed on `u32::MAX` overflow.

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`RELEASE_GATE_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_quorum_fail_closed_and_verdict_downgrade_monotonic`
- `kani_release_gate_accounting_exact_conservation`
