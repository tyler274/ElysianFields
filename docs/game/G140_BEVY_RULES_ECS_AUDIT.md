# G140 Bevy Rules ECS Audit

Audit and hardening of `crates/ef-bevy-rules-ecs/src/` with focused regression
tests in `crates/ef-bevy-rules-ecs/tests/g140_bevy_rules_ecs_audit_tests.rs`.

## Findings & Fixes

1. **Removed 3 `.unwrap()` panic sites (`src/schedule.rs`)**:
   - Replaced `PlayerSeat` and `PrintedCharacteristics` `.unwrap()` calls in
     `validate_single_action` and `apply_action_inner` with fail-closed
     `ok_or(...)` / `let Some(...) else { return; }`.
2. **Saturating counter conversions (`src/swarm.rs`)**:
   - Replaced `bucket.plus_one_counters as u32` and
     `bucket.minus_one_counters as u32` with
     `u32::try_from(...).unwrap_or(u32::MAX)`.
3. **Pure-ASCII source hygiene (8 `src/*.rs` files)**:
   - Replaced 19 non-ASCII `U+2013` en-dashes and `U+2014` em-dashes in
     comments/docs across `components.rs`, `events.rs`, `layers.rs`, `lib.rs`,
     `parity.rs`, `replication.rs`, `schedule.rs`, and `turn.rs` with ASCII
     `-`. All 15 `src/*.rs` files are now strictly pure ASCII.
4. **Verified clean**:
   - Bounded `MAX_SBA_FIXED_POINT_ITERATIONS` (`32`) and
     `max_auto_passes_per_cycle` (`16`) loop caps.
   - Intact zero-escape formal proofs in `layer_order_and_sba_bounds.rs`.
   - Zero `unsafe` (`#![forbid(unsafe_code)]`), zero floating-point math.
