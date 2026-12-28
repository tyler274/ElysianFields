# Tournament Bo3 Sideboard Guides, Wishboard, and Match-Clock Rules

Pure-ASCII specification for
`crates/ef-sideboard-bo3-ux/src/tournament_clock_and_wishboard.rs`. The crate
enforces `#![forbid(unsafe_code)]`, runs with default features (zero Bevy), and
compiles cleanly for `wasm32-unknown-unknown`.

## 1. Components

1. **Matchup Sideboard In/Out Guides (`SideboardGuide`, `validate_and_apply_guide`)**
   - Supports separate on-play and on-draw plans (`on_play: bool`) with
     deterministic FNV-1a digests reused from `ef-core`.
   - Enforces balanced card counts (`total_in == total_out`), verifies every
     `in` card exists in the original sideboard pool and every `out` card exists
     in the mainboard, and atomically preserves mainboard, sideboard, and total
     card counts.

2. **10-Card Commander Rule-0 Wishboard (`CommanderWishboard`, `execute_wish_swap`)**
   - Disabled by default (`WishboardMode::Disabled`); Rule-0 opt-in enables up
     to `COMMANDER_WISHBOARD_MAX_CARDS = 10` cards.
   - Validates non-basic singleton uniqueness, WUBRG color-identity subset
     compliance, total card conservation across `main_99 + wishboard`, and
     optional `CompanionKind` restriction checks via `check_companion`.

3. **Bo3 Match Clock & Overtime Turns (`Bo3MatchClock`)**
   - Tracks independent per-player chess clocks (`DEFAULT_PLAYER_CHESS_CLOCK_MS = 25 min`)
     and round clock (`DEFAULT_ROUND_CLOCK_MS = 50 min`) with saturating
     monotonic subtraction (`>= 0`).
   - Enters `EXTRA_OVERTIME_TURNS = 5` extra turns on round expiry and resolves
     cleanly to game-score winner or `DrawByOvertimeTurns`.
   - Handles clock expiry (`WinnerByClockExpiry`), concession
     (`WinnerByConcession`), and 2-win match completion (`WinnerByScore`).

4. **Anti-Slowplay Tracker (`AntiSlowPlayTracker`)**
   - Tracks per-seat idle priority duration against `threshold_ms` (default
     `30_000 ms`), resets on meaningful game action, and escalates cleanly:
     `Normal -> Warning -> FinalWarning -> GameLossPenalty`.

5. **Formal Verification (`#[cfg(kani)]`)**
   - `verify_sideboard_swap_conserves_total_deck_size`: proves arbitrary swaps
     fail closed when invalid and conserve total, mainboard, and sideboard
     counts identically.
   - `verify_match_clock_monotonic_and_non_negative`: proves saturating clock
     ticks are strictly non-increasing and never underflow.

## 2. Verification Commands

Run offline with `CARGO_BUILD_JOBS=2` and `-j 2`:

```bash
cargo fmt -p ef-sideboard-bo3-ux -- --check
cargo clippy --offline -j 2 -p ef-sideboard-bo3-ux --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-sideboard-bo3-ux
cargo test --offline -j 2 -p ef-sideboard-bo3-ux
python3 scripts/check_wall.py
```
