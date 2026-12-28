# G144 Roguelike Session, Equations, Betrayal Director, and Genre Bridge Audit

## Scope

Audited four roguelike, betrayal, and cross-genre transition crates for
save/equation bounds, betrayal/ante starter-protection invariants, privacy
isolation, and deterministic seeded execution:

1. `crates/ef-divergent-roguelike-session`
2. `crates/ef-divergent-universe-equations`
3. `crates/ef-raccoon-betrayal-director`
4. `crates/ef-inscryption-genre-bridge`

## Findings

Zero blocking production defects found across all four crates.

### Verified Invariants

- **`ef-divergent-roguelike-session`**: `validate_floor_step_pure`,
  `advance_run_floor_pure`, and `validate_player_hp_state_pure` fail closed on
  invalid floor jumps and non-positive or oversized `max_hp`;
  `grant_curios_bounded_pure` conserves `granted + rejected == requested`;
  `CurrencyLedger::verify_conservation` uses checked arithmetic for
  `wallets + spent + taxed == minted`; `discounted_price` avoids overflow at
  `u64::MAX`. (Non-blocking note: `RunRng::next_usize` / `next_range_u64` use
  modulo rather than rejection sampling; determinism is unaffected.)
- **`ef-divergent-universe-equations`**: `evaluate_equation_bounds` clamps
  blessing counts to `HARD_PATH_BLESSING_CAP` (`32`);
  `compute_extraction_scaling` caps linear-plus-synergy multipliers to
  `MAX_REWARD_MULTIPLIER_BPS` (`50_000`) and `MAX_HAZARD_MULTIPLIER_BPS`
  (`40_000`); `settle_extraction_outcome` preserves `starter_decks_count`,
  `learned_design_mask`, `banked_materials`, and `banked_gem_shards` on both
  `Failed` and `Betrayed` outcomes.
- **`ef-raccoon-betrayal-director`**: `split_bounty_pool_exact_pure` conserves
  `u128` totals exactly across `1..=MAX_RAID_SEATS`; truce countdowns decline
  monotonically; self-betrayal, out-of-range seats, and active truces fail
  closed; `audit_view_zero_leak` blocks pre-reveal secret leaks and never
  permits secret tokens in client views; `run_fairness_soak` is deterministic.
- **`ef-inscryption-genre-bridge`**: `apply_cross_genre_handoff` preserves
  `starter_decks_intact`, grows `learned_design_mask` strictly append-only via
  bitwise OR, keeps `HostValidationOnly` privacy closed unless explicitly
  overridden, and forfeits only `pending_raid_shards` on failed extraction;
  `GenreRouter::restore_snapshot` rejects tampered digests and dormant
  entrypoints.

## New QA Suites

- `crates/ef-divergent-roguelike-session/tests/g144_roguelike_session_audit_qa.rs`
- `crates/ef-divergent-universe-equations/tests/g144_du_equations_audit_qa.rs`
- `crates/ef-raccoon-betrayal-director/tests/g144_betrayal_director_audit_qa.rs`
- `crates/ef-inscryption-genre-bridge/tests/g144_genre_bridge_audit_qa.rs`
