# G142.42: Draft/Sealed Engine & Replay Theater QA

## Scope

Zero `Cargo.toml` or `Cargo.lock` edits; targeted QA regression coverage across:

1. **`crates/ef-draft-sealed-engine`** (`tests/g142_draft_sealed_qa.rs`):
   - Deterministic seeded 15-card booster collation, exact rarity slot counts (`PACK_RARE_MYTHIC_SLOTS`, `PACK_UNCOMMON_SLOTS`, `PACK_COMMON_SLOTS`, `PACK_LAND_WILDCARD_SLOTS`), and 6-pack Sealed pool uniqueness.
   - `DraftRingGuard` duplicate-ID, out-of-bounds seat, missing card, L-R-L pack rotation, premature round transition, and `step_draft_pick_pure` conservation checks.
   - `SealedPoolGuard` 40-card deck floor, duplicate-ID rejection, and `main + side == total_opened` conservation, plus deterministic 8-seat `run_draft_sealed_showcase()`.

2. **`crates/ef-replay-theater-format`** (`tests/g142_replay_theater_qa.rs`):
   - IEEE CRC-32 check vector, `ReplayChunkSequenceTracker` magic/version/length/monotonicity/checksum tamper rejections.
   - `ReplayFrameGuard` zero-limit, strict sequence, non-decreasing timestamp, frame-count cap, and Book 1-4B spoiler blocking.
   - Closed-decklist spectator/rival/owner isolation, pre-end `PostGameJudge` denial, post-game reveal, and zero-leak live archive spectator redaction via `verify_no_hidden_leak`.
   - `ReplayScrubber` frame bounds, forward/backward stepping parity, `verify_all_ticks_seek_parity`, and deterministic `run_replay_theater_showcase()` parity.

## Bugs Uncovered

- None. All audited invariants passed on the existing implementation.

## Verification Summary

- `cargo fmt -p ef-draft-sealed-engine -p ef-replay-theater-format -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-draft-sealed-engine -p ef-replay-theater-format --all-targets -- -D warnings`: PASS (0 warnings, 0.49s)
- `cargo test -j 2 --offline --locked -p ef-draft-sealed-engine -p ef-replay-theater-format --lib --tests`: PASS (`75/75`: `ef-draft-sealed-engine` `37/37`, `ef-replay-theater-format` `38/38`)
- `python3 scripts/check_wall.py`: PASS (`3697 file(s) scanned, 0 violations`)
