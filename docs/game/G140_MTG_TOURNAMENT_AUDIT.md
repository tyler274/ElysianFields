# G140 Audit Report: `ef-mtg-tournament`

## Scope

Audited all 6 source files under `crates/ef-mtg-tournament/src/`:

- `lib.rs`
- `formats.rs`
- `swiss.rs`
- `commander_swiss_and_ante_gate.rs`
- `swiss_pairing_and_tiebreaker_bounds.rs`
- `corpus_runner.rs`

Baseline invariants verified: zero `unsafe` blocks, zero production `unwrap()`/`expect()`/`panic!`, `total_cmp` used for floating-point tiebreaker sorting, and all 4 zero-escape Kani proof harnesses intact (2 in `commander_swiss_and_ante_gate.rs`, 2 in `swiss_pairing_and_tiebreaker_bounds.rs`).

## Findings and Remediations

1. **HIGH -- Unbounded exponential backtracking in Swiss pairers (`swiss.rs`, `swiss_pairing_and_tiebreaker_bounds.rs`)**
   - Issue: Both `backtrack_pairs` and `backtrack_pair` explored up to `(n-1)!!` branches with no node budget, risking hangs on unsatisfiable repeat-opponent graphs.
   - Fix: Added `MAX_SWISS_BACKTRACK_NODES = 4_096` to `swiss.rs` (falling back cleanly to rematch-allowed pairing) and `MAX_PAIRING_BACKTRACK_NODES = 4_096` to `swiss_pairing_and_tiebreaker_bounds.rs` (failing closed with `NoRepeatFreePairingAvailable`).

2. **MEDIUM -- Unbounded `player_count`, `rounds`, `games_per_format`, and `max_turns_per_game` (`swiss.rs`, `corpus_runner.rs`)**
   - Issue: `run_swiss_tournament` accepted arbitrarily large `player_count` and `rounds` (even shrinking `> u32::MAX` silently to `8` via `unwrap_or(8)`). `run_tournament_corpus` did not clamp `games_per_format` or `max_turns_per_game`.
   - Fix: Added `MAX_SWISS_PLAYERS = 256` and `MAX_SWISS_ROUNDS = 64` validation in `run_swiss_tournament`, switched `faced_counts`/standing totals to saturating arithmetic, and clamped `games_per_format` (`1_000`) and `max_turns_per_game` (`1_000`) in `run_tournament_corpus`.

3. **MEDIUM -- Duplicate `player_id` seating and `as u32` cast in `commander_swiss_and_ante_gate.rs`**
   - Issue: `pair_commander_swiss_round` did not deduplicate `entrants` by `player_id`, allowing the same player to be seated multiple times in one pod. Also used raw `count() as u32` and non-wrapping `round_number as usize + pod_index`.
   - Fix: Tracked seen IDs via `BTreeSet` (rejecting duplicates with `"duplicate_player_id"`), switched `starter_protected_count` to `u32::try_from(...).unwrap_or(u32::MAX)`, and used `wrapping_add` for pod rotation.

4. **MEDIUM -- Missing crate-root `#![forbid(unsafe_code)]` (`lib.rs`)**
   - Issue: `#![forbid(unsafe_code)]` was present only in `swiss_pairing_and_tiebreaker_bounds.rs`.
   - Fix: Added `#![forbid(unsafe_code)]` at crate root in `src/lib.rs`.

5. **LOW -- Non-ASCII em-dash in `corpus_runner.rs`**
   - Issue: Line 1197 contained a literal `U+2014` em-dash in a diagnostic format string.
   - Fix: Replaced with ASCII `-`; all 6 `src/*.rs` files are now strictly pure ASCII.

## Verification

Added regression suite `crates/ef-mtg-tournament/tests/g140_mtg_tournament_audit_tests.rs` (3 tests) and verified offline with `cargo fmt --check`, `cargo clippy --lib --tests --offline --locked -- -D warnings`, `cargo test --lib --tests --offline --locked`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`, and clean-room ASCII scans.
