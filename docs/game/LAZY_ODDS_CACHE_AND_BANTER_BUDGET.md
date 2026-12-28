# Lazy Draw-Odds Cache and HSR Banter Budget

Pure-integer, zero-Bevy, offline-only optimization and rate-limiting module in
`crates/ef-live-ai-director/src/lazy_odds_cache_and_banter_budget.rs`.

## Deliverables

1. **Bounded Lazy Draw-Odds Cache (`LazyOddsCache`)**:
   - Directly addresses the unoptimized `p95 = 3538 us` hypergeometric batch tail
     observed in the complex board-state CPU stress profiler.
   - Keyed by `(library_digest, hand_size, draw_count)` in a deterministic
     `BTreeMap` capped at `MAX_ODDS_CACHE_ENTRIES = 256` with oldest-entry eviction.
   - Computes exact `u128` GCD-cancelled hypergeometric BPS (`0..=10_000`) strictly
     on cache miss; exposes `invalidate_for_library` and `invalidate_all`.
2. **Rate-Limited Banter Budget (`BanterBudgetGuard`)**:
   - Enforces pure-integer `u64` cooldown ticks, monotonic ticks, and per-pod caps.
   - Reuses `scrub_director_line_ascii` (Book 1-4B Spoiler Firewall) and
     `DIRECTOR_COMMERCIAL_FALLBACK_UUID` under `DirectorDistributionMode::Commercial`.
3. **Kani Proofs (zero assumption-escape primitives)**:
   - `prove_banter_budget_enforces_cap_and_cooldown`
   - `prove_hypergeom_hit_bps_bounded_and_exact_endpoints`
