# Swiss Tournament Pairing, Bye Conservation & 33% Tiebreaker Bounds

Module: `crates/ef-mtg-tournament/src/swiss_pairing_and_tiebreaker_bounds.rs`
Tests: `crates/ef-mtg-tournament/tests/swiss_pairing_and_tiebreaker_bounds_tests.rs`

Pure-integer, zero-Bevy, `wasm32`-clean guard module reusing
`commander_swiss_and_ante_gate::{SWISS_BPS_SCALE, SWISS_OMW_FLOOR_BPS}`
(zero new local hash helpers).

## Invariants

1. **Repeat-Free Swiss Round Pairing**:
   - `pair_swiss_round_no_repeats` sorts deterministically by
     `(Reverse(match_points), player_id)` and finds a repeat-free matching via
     backtracking, failing closed when no repeat-free pairing exists.
   - `verify_swiss_round_plan` checks exact participant coverage and zero
     repeat opponents.
2. **Bye Conservation**:
   - Exactly `player_count % 2` byes per round (`0` even, `1` odd).
   - Never assigns a second bye to the same entrant; fails closed with
     `NoEligibleByePlayer` when exhausted.
3. **Official 33% Floor Tiebreakers (`3_300..=10_000` bps)**:
   - `clamp_tiebreaker_bps_pure`, `win_percentage_bps_clamped_pure`, and
     `average_opponent_tiebreaker_bps` clamp all OMW%/GW% metrics cleanly into
     `3_300..=10_000` bps with zero div-by-zero panics.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`SWISS_PAIRING_BOUNDS_KANI_HARNESS_COUNT == 2`):

1. `verify_tiebreaker_33pct_floor_and_bye_conservation`
2. `verify_repeat_pair_guard_and_omw_bounds`
