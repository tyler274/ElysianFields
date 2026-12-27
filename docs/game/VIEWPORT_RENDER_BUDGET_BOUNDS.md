# Viewport Resolution Scale and Pass Budget Bounds

Pure-integer, zero-Bevy default module in
`crates/ef-render-viewport-plan/src/resolution_scale_and_pass_budget_bounds.rs`.

## Guarantees

1. **Dynamic resolution scaling (`compute_scaled_viewport_pure`)**:
   - Clamps scale factor to `5_000..=10_000` bps (`50%..=100%`).
   - Aligns both axes to even pixel dimensions within `320..=7_680 px` for
     upscaler compatibility.
2. **Frame-graph pass budget allocation (`allocate_pass_budgets_pure`)**:
   - Reuses `PlatformRenderTarget` (`16_667 us` Desktop/Mobile, `33_333 us`
     Browser WebGPU).
   - Uses overflow-safe `u128` floor scaling so `total_allocated_us <= frame_budget_us`
     unconditionally, selecting `FullQuality`, `ScaledResolution`, or
     `ReducedEffects`.
3. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_scaled_viewport_even_and_bounded`
   - `prove_pass_budget_allocation_never_exceeds_frame_budget`
