# MTG Bot AI Draw-Odds, Lethal & Mana Reservation Bounds

Module: `crates/ef-mtg-bot-ai/src/mulligan_mana_and_combat_eval_bounds.rs`
Tests: `crates/ef-mtg-bot-ai/tests/mulligan_mana_and_combat_eval_bounds_tests.rs`

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean evaluation
bounds reusing `privacy_scoring_and_bounds::BOT_BPS_SCALE` (`10_000`) with zero
new local hash helpers.

## Invariants

1. **Draw-Odds-Weighted Line Selection**:
   - `score_draw_odds_line_pure` scales `base_value` by clamped odds
     (`0..=10_000` bps) monotonically for non-negative base values.
   - `select_best_bot_line` honors mana reservation on sorcery-speed lines and
     breaks ties deterministically by lowest `line_id`.
2. **Lethal Attack Detection**:
   - Checks both normal life lethality (`unblocked_power >= defender_life`) and
     single-commander lethal (`prior + unblocked >= 21`, CR 903.10a).
3. **Mana Reservation Conservation**:
   - `reserved_for_interaction + spendable_mainphase == total_mana`, capped at
     `MAX_INTERACTION_RESERVE_MANA = 8`, and `0` when no instant is in hand.
4. **Bounded Search Depth**:
   - `clamp_search_depth_pure` clamps into `1..=6`; `step_search_depth_pure`
     never advances past the clamped cap.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`BOT_EVAL_BOUNDS_KANI_HARNESS_COUNT == 2`):

1. `verify_mana_reservation_and_search_depth_bounds`
2. `verify_lethal_detection_and_draw_odds_monotonicity`
