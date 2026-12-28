# G140 Commander Smart Bots Audit

Audit and hardening of `crates/ef-commander-smart-bots/src/` with focused
regression tests in
`crates/ef-commander-smart-bots/tests/g140_commander_smart_bots_audit_tests.rs`.

## Findings & Fixes

1. **Lethal burn wrapping bug (`src/bot.rs`)**:
   - `s.life <= dmg as i32` wrapped negative when `dmg > i32::MAX`, causing the
     bot to miss lethal burn targets.
   - Replaced both comparisons with `i64::from(s.life) <= i64::from(dmg)`.
2. **Overflow panics on extreme creature stats and land/mana sums (`src/bot.rs`)**:
   - Hardened `creature_value`, double-blocker evaluation (`p1 + p2`, `t1 + t2`,
     `creature_value(b1) + creature_value(b2)`), mulligan mana-value scoring,
     and land `fixing_bonus` / `color_match` sums with `saturating_add` /
     `saturating_mul` / `saturating_sub` and `try_from`.
3. **Saturating narrowing conversions (`src/bot.rs`, `src/threat.rs`, `src/probability_policy.rs`)**:
   - Replaced `.len() as u32`, `.count() as u32`, and `opp.hand_count as i64`
     casts with `try_from(...).unwrap_or(...)`, and switched
     `build_deck_odds_snapshot_from_view` counters to `saturating_add(1)`.
4. **Pure-ASCII source hygiene (`src/swarm.rs`)**:
   - Replaced the single non-ASCII em dash (`U+2014`) in `src/swarm.rs:802`
     with ASCII `-`. All `src/*.rs` files are now strictly pure ASCII.
5. **Verified clean**:
   - Zero `unsafe` (`#![forbid(unsafe_code)]`), zero floating-point math, zero
     proof-escape assumptions, zero literal gated tokens, and zero
     division-by-zero paths in `hypergeom_at_least_one_bps` or
     `bounded_hypergeom_at_least_k_clamped_bps`.
