# VRAM Estimator and 60/120/144 FPS Frametime Bounds

Pure-integer, zero-Bevy default module in
`crates/ef-crossplatform-perf-hud/src/vram_estimator_and_frametime_budget_bounds.rs`.

## Guarantees

1. **Zero-restart VRAM budget estimator (`estimate_vram_budget_pure`)**:
   - Reuses `PlatformTarget`, `ARENA_WATERMARK_HIGH_PCT` (`85%`), and
     `ARENA_WATERMARK_CRITICAL_PCT` (`95%`).
   - Exactly sums `textures_mb + solari_tlas_mb + hosiery_hair_mb + weather_rt_mb`
     in `u64` against Desktop (`8_192 MiB`), Browser WASM (`1_024 MiB`), and
     Mobile (`1_848 MiB`) caps, returning `Safe` / `Warn` / `OverBudget`.
2. **60/120/144 FPS frametime p95 checks (`evaluate_p95_frametime_pure`)**:
   - Enforces `16_667 us` (60 FPS), `8_333 us` (120 FPS), and `6_944 us`
     (144 FPS) envelopes with `OnTarget` / `NearBudget` (`>= 85%`) /
     `OverBudget` verdicts and exact `over_by_us` delta.
3. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_vram_estimate_conserves_components_and_tiers`
   - `prove_frametime_budget_monotonic_and_sound`
