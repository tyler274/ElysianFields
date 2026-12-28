# Elysian Smoke Probe & Latency Bounds

Module: `elysian_smoke::smoke_probe_and_latency_bounds`

## Invariants

1. **Smoke probe-count ceiling clamping (`1..=MAX_SMOKE_PROBES`)**:
   - `clamp_smoke_probe_cap_pure` idempotently clamps probe caps into `1..=256` (`DEFAULT_SMOKE_PROBE_CAP = 32`).
   - `validate_smoke_probe_count_pure` fails closed on zero probes or counts exceeding the clamped cap.
2. **Exact pass/fail/skip outcome conservation (`passed + failed + skipped == total`)**:
   - `SmokeOutcomeAccounting::record_pure` updates counters atomically using checked `u32` arithmetic.
   - `validate_smoke_outcome_conservation_pure` and `is_conserved` reject any mismatch or `u32` overflow.
3. **Per-probe latency ms budget checking**:
   - `clamp_probe_latency_budget_ms_pure` clamps budgets into `10..=60_000` ms (`DEFAULT_PROBE_LATENCY_BUDGET_MS = 2_000`).
   - `check_probe_latency_ms_pure` fails closed when observed latency exceeds the clamped budget.

## Verification

- Integration tests cover cap clamping, latency rejection, and `u32::MAX` overflow safety.
- `SMOKE_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify probe/latency bounds and exact outcome conservation.
- The crate and module remain `#![no_std]`, `#![forbid(unsafe_code)]`, pure integer, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatible.
