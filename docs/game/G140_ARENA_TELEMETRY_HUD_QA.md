# G140 Arena Telemetry HUD QA

Integration QA report for `crates/ef-arena-telemetry-hud`, implemented in
`crates/ef-arena-telemetry-hud/tests/g140_arena_telemetry_hud_qa_tests.rs`.

## Scope

1. **Telemetry ring window clamping and percentile monotonicity**:
   - Exercises `clamp_telemetry_window_cap_pure`, `window_push_len_pure`,
     `percentile_index_pure`, `enforce_percentile_ordering_pure`, and
     `compute_percentiles_from_sorted_pure`.
   - Verifies `TelemetryRingWindow` overwrites oldest samples cleanly at
     capacity while preserving `min_us <= p50_us <= p95_us <= p99_us <= max_us`.
   - Note: telemetry metrics in this crate use pure integer microseconds and
     draw-call counts (preventing NaN/Inf by construction); VRAM budgets live in
     sibling GPU crates.
2. **Frame-budget and draw-call alert tier escalation**:
   - Verifies monotonic `FrameBudgetAlertTier` transitions across frame-time
     thresholds (`ELEVATED`, `WARNING`, `CRITICAL`) and independent draw-call
     budget thresholds, plus `from_rank_clamped` saturation.
3. **WCAG palettes, pure-ASCII readouts, and fail-closed validation**:
   - Confirms all 5 `ColorVisionProfile` palettes emit unique pure-ASCII shape
     glyphs meeting WCAG AA (`AAA` for `HighContrast`).
   - Verifies fail-closed rejection on malformed hex colors, zero/oversized
     token counts, and excessive hesitation durations.
4. **Showcase determinism and pure-ASCII narration**:
   - Verifies repeated `run_arena_telemetry_hud_showcase()` calls emit identical
     digests within draw-call and 3D entity budgets with pure-ASCII narration
     events.
