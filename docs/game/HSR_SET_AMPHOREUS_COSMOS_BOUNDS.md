# Amphoreus and Cosmic Paths Set Collector and Rarity Bounds

This document summarizes the deterministic bounds enforced by
`ef_hsr_set_amphoreus_cosmos::set_collector_number_and_rarity_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Module enforces `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Compatible with `wasm32-unknown-unknown` under default features.

2. **Unique Sequential Collector Numbers**
   - Reuses `AMPHOREUS_SET_CODE` and `COSMIC_PATHS_SET_CODE`.
   - `validate_collector_number_in_bounds_pure` enforces `1 <= set_size <= 1_000`
     and `1 <= collector_number <= set_size`.
   - `validate_sequential_collector_numbers_pure` verifies via a deterministic
     `BTreeSet` that every number in `1..=set_size` appears exactly once with
     zero duplicates and zero gaps.

3. **Rarity Distribution Conservation**
   - `RarityDistribution::checked_total` sums `common + uncommon + rare + mythic`
     using `u32::checked_add`.
   - `validate_rarity_distribution_pure` fails closed on `u32` overflow or any
     mismatch against `expected_total`.

4. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_collector_number_range_bounds_exact`
     - `kani_rarity_distribution_conservation_exact`
