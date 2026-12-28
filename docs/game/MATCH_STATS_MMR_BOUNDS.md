# Match Stats Integer Elo/MMR & History Ring Bounds

`ef-match-stats-profile-ux::mmr_elo_and_history_ring_bounds` provides overflow-safe integer Elo/MMR updates, safe zero-games win-rate basis points (`0..=10_000`), and a bounded FIFO Commander match history ring reusing `commander_ratings_and_trophies`, `rate_bps`, and `Fnv1a`.

## Guarantees

- **Bounded Integer Elo/MMR Updates**: `compute_elo_delta_pure` and `apply_bounded_elo_update_pure` clamp inputs and K-factors, keep deltas within `[-MAX_ELO_DELTA, MAX_ELO_DELTA]`, and keep resulting ratings strictly within `[MIN_POD_RATING, MAX_POD_RATING]`.
- **Safe Win-Rate Basis Points**: `win_rate_bps_safe_pure` returns `0` for `total_games == 0`, clamps `wins <= total_games`, and delegates to `rate_bps` (`0..=10_000`).
- **Bounded History Ring**: `CommanderMatchHistoryRing` clamps capacity into `1..=64`, validates `pod_size` (`2..=4`) and `placement` (`1..=pod_size`), evicts oldest entries first, tracks both lifetime and recent-window win rates, and hashes via `crate::Fnv1a`.

## Formal Proof Harnesses

- `kani_elo_update_clamped_and_delta_bounded`: proves rating bounds and delta ceiling for arbitrary inputs.
- `kani_win_rate_bps_safe_zero_and_bounded`: proves zero-games safety, `0..=10_000` bps bounds, and ring capacity clamping.
