# Commander Pod Elo Ratings, Archetype Analytics & Lapidary Trophy Showcase

This document describes the pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean,
floating-point-free extension added to
`crates/ef-match-stats-profile-ux/src/commander_ratings_and_trophies.rs`.

## 1. Zero-Sum 4-Player Commander Pod Elo Ratings

- `pairwise_expected_bps(a, b)` maps clamped rating difference `[-800, +800]`
  antisymmetrically onto `[1_000, 9_000]` BPS around `5_000`, guaranteeing
  `E(a, b) + E(b, a) == 10_000` with zero floating-point drift.
- `apply_pod_rating_update(ratings, placements, k_factor)` aggregates all 6
  unordered pairwise comparisons in a 4-player pod (supporting ties) and
  conserves any integer-division remainder onto the top-placed seat so
  `raw_deltas.iter().sum::<i32>() == 0`.
- All resulting ratings are strictly bounded in
  `[MIN_POD_RATING (100), MAX_POD_RATING (4_000)]`.

## 2. Per-Commander & Archetype Analytics

`compute_archetype_analytics` and `compute_commander_archetype_rows` aggregate
`ArchetypeMatchEntry` rows across all 12 `CommanderArchetype` categories using
pure integer BPS (`win_rate_bps`, `expected_fair_win_rate_bps`,
`delta_vs_fair_bps`, and `avg_turn_x100`).

## 3. Strictly Monotonic Lapidary Trophy Case

`LapidaryTrophyCase` tracks:

- `learned_designs: BTreeSet<String>` (append-only, never decreases)
- `peak_essex_cut_score_bps` (monotonically clamped to `0..=10_000`)
- `essex_masterworks_forged`, `reverse_pavilion_carvings`,
  `front_signet_carvings`
- `storm_victories`, `severe_rain_victories`, `thunder_finishers`

No removal, reset, or decrement APIs exist; `merge_monotonic` computes design
union plus elementwise `max`.

## 4. Formal Kani Verification

Two unconditional (no assumption-escape primitive) harnesses live under
`#[cfg(kani)]` in `commander_ratings_and_trophies.rs`:

1. `verify_pod_rating_zero_sum_and_floor_ceiling`: proves exact zero-sum raw
   deltas, bounded step size, and `[100, 4_000]` rating invariants.
2. `verify_trophy_case_strictly_monotonic`: proves no `TrophyEvent` ever
   decreases a counter or lowers `peak_essex_cut_score_bps`.

## 5. Offline Verification Commands

```bash
cargo fmt -p ef-match-stats-profile-ux -- --check
cargo clippy --offline -j 2 -p ef-match-stats-profile-ux --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-match-stats-profile-ux
cargo test --offline -j 2 -p ef-match-stats-profile-ux
python3 scripts/check_wall.py
```
