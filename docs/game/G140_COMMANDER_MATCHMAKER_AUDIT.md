# G140.333 Audit and Fix: `ef-commander-matchmaker`

Pure-ASCII audit and hardening of `crates/ef-commander-matchmaker/src/` covering matchmaking queue/bracket/Elo parity, seat caps, duplicate/empty join rejection, overflow safety, and pure-ASCII hygiene.

## Findings & Fixes

1. **Pure-ASCII & `unsafe` hygiene (PASS)**: Zero non-ASCII bytes and zero `unsafe` across all 8 source files (3,756 lines).
2. **Signed `i32` overflow/sign-flip in Elo update (FIXED)**:
   - `SeasonLeaderboard::record_multiplayer_scores` computed `sorted_scores[j].2 - sorted_scores[i].2` using raw `i32` subtraction, which panicked in debug or wrapped negative in release when extreme ratings spanned more than `i32::MAX` (flipping favorite/underdog expected score).
   - Replaced with `sorted_scores[j].2.saturating_sub(sorted_scores[i].2)`.
   - Widened `sum_delta` accumulator to `i64` with `saturating_add`/`saturating_sub` on remainder distribution.
   - Replaced `before_decay - next_elo` in `SeasonLeaderboard::advance_season` with `before_decay.saturating_sub(next_elo)`.
3. **Empty/whitespace `player_id` parity in queue (FIXED)**:
   - `SeasonLeaderboard::register_player` rejects empty/whitespace `player_id` with `MatchmakerError::EmptyPlayerId`, whereas `MatchmakerQueue::enqueue` previously accepted `""` and `"   "`.
   - Added `if entry.player_id.trim().is_empty() { return Err(MatchmakerError::EmptyPlayerId); }` at the top of `MatchmakerQueue::enqueue`.

## Files Changed

- `crates/ef-commander-matchmaker/src/leaderboard.rs`: saturating `i32` subtraction in `record_multiplayer_scores`, `i64` `sum_delta` accumulator with saturating remainder adjustments, and saturating `lost` calculation in `advance_season`.
- `crates/ef-commander-matchmaker/src/queue.rs`: reject empty/whitespace `player_id` in `MatchmakerQueue::enqueue`.
- `crates/ef-commander-matchmaker/tests/g140_commander_matchmaker_audit_tests.rs`: 2 focused regression tests covering extreme Elo overflow/season decay and queue empty/duplicate/fair-pod matching.
- `docs/game/G140_COMMANDER_MATCHMAKER_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-commander-matchmaker -- --check`: PASS
- `cargo clippy -j 2 -p ef-commander-matchmaker --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 0.34s)
- `cargo test -j 2 -p ef-commander-matchmaker --lib --test g140_commander_matchmaker_audit_tests --offline --locked`: PASS (2/2: lib 0, `g140_commander_matchmaker_audit_tests` 2/2 [0.01s])
- `python3 scripts/check_wall.py`: PASS (3277 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (0 merge candidates, 0 direct external deps, baseline unchanged)
- Clean-room diff scan: PASS
