# Commander Politics and Tournament Extended QA

## Scope

- Crates: `crates/ef-mtg-politics`, `crates/ef-mtg-tournament`
- Added tests (zero runtime/Cargo edits):
  - `crates/ef-mtg-politics/tests/g141_politics_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)
  - `crates/ef-mtg-tournament/tests/g141_tournament_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)

## Verified Invariants

### `ef-mtg-politics`
- `VoteSession` rejects empty options, empty turn order, out-of-turn ballots, invalid option indices, and duplicate ballots; extra votes tally accurately with deterministic winners/ties.
- `PoliticsBoard` rejects self-deals, non-counterparty acceptances, and non-party breach records.
- `can_lock_escrow_quorum_pure` requires full non-zero quorum; `compute_enforcement_settlement_pure` conserves `winner_payout_units + fee_units == total` and clamps fees at `MAX_ENFORCEMENT_FEE_BPS`.

### `ef-mtg-tournament`
- `pair_swiss_round_no_repeats` handles odd fields with exactly 1 bye, never re-assigns a bye to a player who already had one, avoids repeat pairings, and rejects duplicate entrants.
- Tiebreaker helpers (`clamp_tiebreaker_bps_pure`, `win_percentage_bps_clamped_pure`, `average_opponent_tiebreaker_bps`) stay strictly within `3_300..=10_000` bps even on empty or extreme inputs.
- `run_swiss_tournament` rejects zero players and zero rounds fail-closed, and produces byte-identical standings and `tournament_hash` across repeated runs.

## Observations

- No blocking bugs found during QA.

## Verification

- `cargo fmt -p ef-mtg-politics -p ef-mtg-tournament -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-politics -p ef-mtg-tournament --all-targets -- -D warnings`: PASS (0 warnings, 2.98s)
- `cargo test -j 2 --offline --locked -p ef-mtg-politics -p ef-mtg-tournament --lib --tests`: PASS (`55/55`: `ef-mtg-politics` `37/37` [0, 8, 4, 3, 3, 3, 4, 9, 3]; `ef-mtg-tournament` `18/18` [0, 2, 3, 3, 3, 2, 5])
- `python3 scripts/check_wall.py`: PASS (`3534` file(s) scanned, `0` violations)
- Clean-room scan: `CLEAN_ROOM_DIFF_OK files=3`
