# Divergent Universe Equation Activation and Blessing Bounds

Pure-integer, zero-Bevy module in
`crates/ef-divergent-universe-equations/src/equation_activation_and_blessing_cap_bounds.rs`.

## Guarantees

1. **Per-path blessing cap clamping (`clamp_blessing_count_pure`, `add_blessing_clamped_pure`)**:
   - Caps configurable path limits at `HARD_PATH_BLESSING_CAP` (`32`, default `16`).
   - Saturating addition returns `(next, applied)` with zero overflow.
2. **Equation activation thresholds (`2/1`, `4/2`, `6/3`)**:
   - `highest_equation_tier_pure` evaluates exact primary/secondary thresholds
     monotonically across tiers `0..=3`.
3. **Bounded synergy multiplier (`compute_equation_synergy_bps_pure`)**:
   - Reuses `BASE_BPS` (`10_000`), `MAX_REWARD_MULTIPLIER_BPS` (`50_000`), and
     `ef_core::digest::fnv1a_64`.
   - Monotonic with respect to added blessings and unconditionally bounded in
     `[10_000, 50_000]` bps.
4. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_blessing_cap_and_activation_monotonic`
   - `prove_synergy_multiplier_bps_bounded_and_monotonic`
