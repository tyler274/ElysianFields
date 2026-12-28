# G140 Deep Audit: `ef-divergent-roguelike-session`

Scope: all 10 source files under `crates/ef-divergent-roguelike-session/src/` (`lib.rs`, `error.rs`, `rng.rs`, `star_map.rs`, `blessings.rs`, `economy.rs`, `occurrences.rs`, `roguelike_floor_hp_and_curio_bounds.rs`, `session.rs`, `showcase.rs`). Zero edits to `Cargo.toml`, `Cargo.lock`, or existing `#[cfg(kani)]` harnesses.

## Findings & Fixes Applied

1. **PRNG Full-Range Overflow / Divide-by-Zero (`src/rng.rs`)**:
   - `RunRng::next_range_u64(0, u64::MAX)` computed `max - min + 1`, overflowing `u64` (debug panic or release wrap-to-zero divide-by-zero).
   - Fixed by computing `diff = max - min`, returning `self.next_u64()` when `diff == u64::MAX`, and taking `% (diff + 1)` otherwise.

2. **Economy Basis-Point Precision, Unchecked Indexing & Overflow-Masked Conservation (`src/economy.rs`)**:
   - `evaluate_curio_trigger` (`OnRewardPayout`), `CurrencyLedger::mint_with_tax`, `CurrencyLedger::accrue_interest`, and `discounted_price` multiplied `u64` amounts using `saturating_mul` before dividing by `10_000`, which could under-tax/under-discount large balances. Widened intermediate products to `u128` with checked `u64::try_from` conversion.
   - Replaced direct indexing `self.player_balances[&to]` in `CurrencyLedger::transfer` with `.get(&to).ok_or(RunError::UnknownPlayer { player: to })?`.
   - Switched `CurrencyLedger::verify_conservation` from `saturating_add` to `checked_add` so `wallets + spent + taxed` overflowing `u64` cannot mask a mismatch against `total_minted == u64::MAX`.

3. **Star-Map Invariant Validation Gaps (`src/star_map.rs`)**:
   - `ActMap::verify_invariants` silently ignored dangling `next`/`prev` edges (skipped by BFS) and did not check strict DAG floor ordering or cross-act ID consistency.
   - Hardened `verify_invariants` to reject mismatched `id.act`, dangling outgoing/incoming edges, cross-act edges, non-forward `next` edges (`next.floor <= id.floor`), and non-backward `prev` edges (`prev.floor >= id.floor`).

4. **Session Safety, Overflow, Seat Collision & Log Bounding (`src/session.rs`)**:
   - Rejected `WalletMode::Individual` starting-fragment total overflow (`checked_mul`) in `DivergentRunSession::new` with `RunError::FragmentOverflow` (prevents silent conservation violation on creation).
   - Avoided solo encounter seat collision when the solo player uses `PlayerId(99)` (falls back to `PlayerId(98)`).
   - Replaced panicking signed HP arithmetic (`p.hp - damage_taken + heal_after`, `seat.hp + choice.hp_delta`) and `max_hp` clamp edge cases (`clamp(1, 0)` on tampered state) with saturating ops and safe bounds (`p.max_hp.max(0)`, `seat.max_hp.max(1)`).
   - Hardened `respite_heal` so tampered seats with `hp > max_hp` never lose HP or report negative healing.
   - Added `MAX_ACTION_LOG_ENTRIES = 4_096` and `push_log` helper to bound memory against repeated non-advancing calls (e.g., `respite_heal(p, 0)` or draft rerolls).
   - Pre-checked `total_minted.checked_add(bonus)` in `shop_buy_curio` before spending fragments and removing the shop curio, preventing partial state mutation on overflow.
   - Replaced remaining direct indexing (`self.players[0]`, `matching[...]`, `neg[...]`, `pos_curios[...]`, `shop_mut.card_packs[pack_index]`, `seat.deck[card_index]`) with checked `.first()`/`.get()`/`.get_mut()` and switched counters (`duels_won`, `nodes_cleared`, `next_offer_id`, `upgrades_used`, `removals_used`) to `saturating_add(1)`.

## Non-Blocking Observations / Deferred Notes

- `src/showcase.rs` contains `.expect(...)` calls inside the deterministic showcase runner over the fixed `SHOWCASE_SEED` config (public API returns `DivergentRoguelikeShowcase` directly; verified passing).
- `resolve_node_duel` accrues ActBoss checkpoint interest on `lead_seat` in `WalletMode::Individual` rather than per-seat; left unchanged to avoid altering existing co-op economy payouts during a hardening audit.
- `occurrences.rs` Ruan Mei choice 1 summary mentions only 150 Cosmic Fragments without mentioning the attached `curio_laurel_crown`; left unchanged as cosmetic copy.
- `lib.rs` and `economy.rs` docstrings mention "8 HSR Paths" while `HsrPath::ALL` contains 9 Paths (including Remembrance); left unchanged outside functional scope.
- Clean-room scan verified pure ASCII across all `src/**/*.rs`, `#![forbid(unsafe_code)]` on crate root, bounds module, and new audit test file, zero literal gated tokens, zero absolute paths, zero AI attribution, and zero proof escapes in existing Kani harnesses (untouched).

## Regression Tests Added

`crates/ef-divergent-roguelike-session/tests/g140_divergent_roguelike_session_audit_tests.rs` (6 tests):
- `next_range_u64_full_span_does_not_overflow_or_div_by_zero`
- `economy_u128_tax_discount_interest_and_checked_conservation`
- `individual_wallet_overflow_at_session_creation_fails_closed`
- `solo_player_id_99_does_not_collide_with_encounter_opponent`
- `star_map_verify_invariants_rejects_dangling_cross_act_and_non_forward_edges`
- `extreme_hp_action_log_cap_and_overhealed_respite_stay_safe`
