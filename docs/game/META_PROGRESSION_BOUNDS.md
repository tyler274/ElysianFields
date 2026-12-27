# Meta Progression XP Level and Unlock Tier Bounds

This document summarizes the deterministic bounds enforced by
`ef_meta_progression::xp_level_and_unlock_tier_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Module enforces `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown` under default features.

2. **Monotonic XP Accumulation & Level-Curve Clamping**
   - Reuses `MAX_ASCENSION` as `MAX_ASCENSION_BOUND`.
   - `clamp_max_progression_level_pure` clamps maximum levels into `[1, 200]`
     (default `100`).
   - `cumulative_xp_for_level_pure` defines a strictly monotonic quadratic
     integer curve (`BASE_XP_PER_LEVEL * (L - 1) * L / 2`).
   - `award_xp_bounded_pure` clamps single awards to `1_000_000` XP,
     saturatingly accumulates `total_xp`, and derives `level` monotonically
     inside `1..=eff_max`.

3. **Overflow-Safe XP Award Math**
   - `checked_add_xp_pure` uses `u64::checked_add` and enforces
     `total <= max_total_xp`.

4. **Idempotent Unlock-Tier Claim Bitmask**
   - `claim_unlock_tier_idempotent_pure` rejects tier indices `>= 32` and
     levels below `required_level`, sets each tier bit at most once, and
     returns `newly_claimed: false` on repeated claims.

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_xp_accumulation_and_level_bounds_monotonic`
     - `kani_unlock_tier_claim_idempotent_and_safe`
