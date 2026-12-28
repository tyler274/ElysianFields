# G144 Rules, Cards, Currency Wars, and Roguelike Core Audit

## Scope

Audited four headless domain crates for CR bounds/overflow safety, SBA loop
termination, determinism, starter/singleton protection, and currency/HP
conservation invariants:

1. `crates/ef-mtg-rules`
2. `crates/ef-mtg-cards`
3. `crates/ef-currency-wars`
4. `crates/ef-roguelike-core`

## Findings and Fixes

### Fixed Defects

1. **`crates/ef-mtg-rules/src/state.rs` (`PermanentState::stat_counter_delta`)**
   - Previously converted `+1/+1` and `-1/-1` counter counts independently via
     `i32::try_from(...).unwrap_or(i32::MAX)` before subtracting, causing large
     counter pairs such as `(i32::MAX + 5)` vs `i32::MAX` to cancel to `0`
     instead of `+5`.
   - Fixed by computing `i64::from(plus) - i64::from(minus)` and clamping the
     exact difference into `i32::MIN..=i32::MAX`.

### Verified Invariants (No Blocking Defects Found)

- **`ef-mtg-rules`**: `run_sba_with_replacements` is single-pass (zero unbounded
  SBA loop risk); `check_all_player_loss_sbas` reports simultaneous loss reasons
  without altering `check_state_based_actions`; `TokenStackLedger` and
  `decide_autopass_priority` conserve tokens and fail closed on invalid seats or
  caps.
- **`ef-mtg-cards`**: `audit_evergreen_staples_catalog` passes;
  `catalog_order_independent_digest` is permutation-invariant; WUBRG mask,
  mana-value ceiling, P/T bounds, duplicate ID, singleton exemption, and
  MTGJSON symbol/diagnostic guards fail closed cleanly.
- **`ef-currency-wars`**: `convert_currency_exact_pure`, `spend_sink_pure`, and
  `grant_faucet_reward_pure` enforce exact integer conservation and fail closed
  on zero amounts, zero rates, fee overflow, `u64::MAX` overflow, and
  daily/season/balance caps; `level_odds` sums to `100` for all levels;
  `CoOpRaidLedger` enforces seat count bounds and per-plane transfer caps.
  (Non-blocking observation: `CoOpRaidLedger::transfer_gold` uses `saturating_add`
  on recipient `u32` gold wallet rather than a hard balance ceiling error.)
- **`ef-roguelike-core`**: `validate_roguelike_map_dag` enforces node ceiling
  (`64`), acyclicity across disconnected components, and boss reachability;
  `check_boss_gate` and `BoundedRelicInventory` enforce key, slot, stack, and
  synergy caps; `RunRng` is deterministic SplitMix64; `RoguelikeRunState`
  rejects corrupted snapshots on reload. (Preserved existing
  `RunHpState::apply_damage`/`apply_heal` per-step `i32::MAX` clamp contract
  locked by `g140_roguelike_core_audit_tests`.)

## New QA Suites

- `crates/ef-mtg-rules/tests/g144_mtg_rules_audit_qa.rs`
- `crates/ef-mtg-cards/tests/g144_mtg_cards_audit_qa.rs`
- `crates/ef-currency-wars/tests/g144_currency_wars_audit_qa.rs`
- `crates/ef-roguelike-core/tests/g144_roguelike_core_audit_qa.rs`
