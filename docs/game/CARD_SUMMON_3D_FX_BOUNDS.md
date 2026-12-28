# Card Summon 3D FX Timeline and Cap Bounds

This document summarizes the deterministic bounds enforced by
`ef_card_summon_3d_fx::summon_timeline_and_fx_cap_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Module enforces `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown` under default features (`[]`).

2. **Summon Timeline Phase Progression Bounds**
   - `clamp_summon_duration_ms_pure` clamps durations into `[160, 10_000]` ms.
   - `advance_summon_timeline_pure` advances `elapsed_ms` monotonically while
     maintaining `elapsed_ms <= duration_ms`.
   - `phase_for_progress_pure` maps normalized permille progress (`0..=1_000`)
     monotonically across `Intro -> Manifest -> Peak -> Settle -> Complete`.

3. **Concurrent 3D FX Emitter Cap Clamping**
   - `clamp_emitter_cap_pure` clamps emitter caps into `[1, 1_024]`
     (default `256`, matching `ClarityThrottlePolicy::default()`).
   - `reserve_emitters_bounded_pure` guarantees `active_after <= cap` and
     `granted + rejected == requested`.
   - `select_clamped_mode_for_emitter_budget_pure` reuses `FxMode::demote()` to
     step down fidelity tiers when remaining emitter headroom is exceeded.

4. **Reduced-Motion Flash Ceiling Clamping**
   - Standard ceilings: `1_000` permille intensity, `12` Hz pulse rate.
   - Reduced-motion ceilings: `250` permille intensity, `2` Hz pulse rate.
   - Reduced-motion envelopes are strictly bounded by standard envelopes.

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_summon_timeline_monotonic_and_bounded`
     - `kani_emitter_cap_and_reduced_motion_flash_bounded`
