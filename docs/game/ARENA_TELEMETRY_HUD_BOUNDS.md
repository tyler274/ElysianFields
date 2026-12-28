# Arena Telemetry HUD Window and Frame Budget Bounds

This document summarizes the deterministic bounds enforced by
`ef_arena_telemetry_hud::telemetry_window_and_frame_budget_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Module enforces `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown` under default features (`[]`).

2. **Fixed-Capacity Telemetry Ring Window Bounds**
   - `clamp_telemetry_window_cap_pure` clamps window capacities into `[1, 512]`
     (default `64`).
   - `TelemetryRingWindow::push_sample` overwrites the oldest slot when full,
     preserving `len <= cap` while tracking `total_recorded` saturatingly.

3. **Integer Percentile Ordering Invariant**
   - `percentile_index_pure` computes overflow-safe nearest-rank indices.
   - `enforce_percentile_ordering_pure` and `compute_percentiles_from_sorted_pure`
     guarantee `min_us <= p50_us <= p95_us <= p99_us <= max_us`.

4. **Frame-Budget Alert Tier Clamping**
   - `FrameBudgetAlertTier` defines clamped severity ranks
     `Healthy (0) <= Elevated (1) <= Warning (2) <= Critical (3)`.
   - `classify_frame_budget_alert_pure` reuses `DEFAULT_MAX_DRAW_CALL_BUDGET`
     when `draw_call_budget == 0` and escalates monotonically across both
     frame time and draw-call count.

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_telemetry_window_and_percentile_ordering`
     - `kani_frame_budget_alert_tier_monotonic_and_clamped`
