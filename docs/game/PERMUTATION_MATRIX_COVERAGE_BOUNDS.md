# Permutation Matrix Coverage & Shard Bounds

`ef-commander-permutation-matrix::card_corpus_coverage_and_permutation_bounds` provides pure-integer, zero-Bevy, `wasm32`-clean coverage accounting, saturating Cartesian permutation budgeting, and deterministic disjoint shard partitioning reusing `crate::axes::{BPS_SCALE, fnv1a_64}`.

## Guarantees

- **Checked Coverage Basis Points**: `coverage_bps_checked_pure` fails closed on `total == 0` and `covered > total`, computing exact `u128` floor ratios in `0..=10_000` bps. `assert_monotonic_coverage_pure` rejects regressions.
- **Bounded Cartesian Budgeting**: `cartesian_product_saturating` computes overflow-free products (`0` on empty/zero axis). `clamp_permutation_budget_pure` caps allocation at `min(cap, MAX_PERMUTATION_BUDGET)` (`1_000_000`) and reports truncation.
- **Exact Disjoint Shard Partitioning**: `partition_shards` and `compute_shard_range_pure` produce contiguous half-open ranges `[start, end)` summing exactly to `total`.

## Formal Proof Harnesses

- `kani_coverage_bps_checked_bounded_and_monotonic`: proves fail-closed domain checks, exact endpoints, `0..=10_000` bounds, and budget cap clamping.
- `kani_shard_partition_disjoint_and_conserves_total`: proves contiguity, disjointness, and exact sum conservation across shards.
